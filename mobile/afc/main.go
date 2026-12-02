// Scoped USB access to the standard Apple File Conduit media service.
package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"path"
	"strings"
	"time"
	"unicode/utf8"

	ios "github.com/electricbubble/gidevice"
)

type portableDevice struct {
	ID   string `json:"id"`
	Name string `json:"name"`
}
type entry struct {
	ID        string `json:"id"`
	Name      string `json:"name"`
	Directory bool   `json:"is_dir"`
	Size      *int64 `json:"size"`
}

func validPath(p string) bool {
	return len(p) <= 4096 && utf8.ValidString(p) && strings.HasPrefix(p, "/") && path.Clean(p) == p && !strings.ContainsRune(p, 0)
}
func component(s string) bool {
	return s != "" && s != "." && s != ".." && !strings.ContainsAny(s, "/\x00") && utf8.ValidString(s)
}

type fileInfo struct {
	directory bool
	size      int64
	modified  time.Time
}
type filesystem interface {
	names(string) ([]string, error)
	stat(string) (fileInfo, error)
	open(string) (io.ReadCloser, error)
}
type media struct{ client ios.Afc }

func (m media) names(p string) ([]string, error) { return m.client.ReadDir(p) }
func (m media) stat(p string) (fileInfo, error) {
	i, err := m.client.Stat(p)
	if err != nil {
		return fileInfo{}, err
	}
	return fileInfo{i.IsDir(), i.Size(), i.ModTime()}, nil
}
func (m media) open(p string) (io.ReadCloser, error) { return m.client.Open(p, ios.AfcFileModeRdOnly) }

func list(fs filesystem, p string) ([]entry, error) {
	if !validPath(p) {
		return nil, errors.New("invalid media folder")
	}
	names, err := fs.names(p)
	if err != nil {
		return nil, err
	}
	rows := make([]entry, 0, len(names))
	for _, name := range names {
		if name == "." || name == ".." || name == "" {
			continue
		}
		if !component(name) {
			return nil, errors.New("invalid filename in AFC response")
		}
		id := path.Join(p, name)
		info, err := fs.stat(id)
		if errors.Is(err, ios.ErrAfcStatNotExist) {
			continue
		}
		if err != nil {
			return nil, err
		}
		row := entry{ID: id, Name: name, Directory: info.directory}
		if !info.directory {
			if info.size < 0 {
				return nil, errors.New("invalid AFC file size")
			}
			n := info.size
			row.Size = &n
		}
		rows = append(rows, row)
	}
	return rows, nil
}

func export(fs filesystem, remote, local string) (int64, error) {
	if !validPath(remote) || remote == "/" {
		return 0, errors.New("invalid media file")
	}
	before, err := fs.stat(remote)
	if err != nil {
		return 0, err
	}
	if before.directory || before.size < 0 {
		return 0, errors.New("select a regular media file")
	}
	in, err := fs.open(remote)
	if err != nil {
		return 0, err
	}
	defer in.Close()
	out, err := os.OpenFile(local, os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0600)
	if err != nil {
		return 0, err
	}
	complete := false
	defer func() {
		out.Close()
		if !complete {
			os.Remove(local)
		}
	}()
	remaining := before.size
	buf := make([]byte, 64*1024)
	for remaining > 0 {
		chunk := buf
		if int64(len(chunk)) > remaining {
			chunk = chunk[:int(remaining)]
		}
		n, readErr := in.Read(chunk)
		if n > len(chunk) {
			return 0, errors.New("invalid AFC file response")
		}
		if n > 0 {
			if _, err = out.Write(chunk[:n]); err != nil {
				return 0, err
			}
			remaining -= int64(n)
		}
		if remaining != 0 && (readErr != nil || n <= 0) {
			return 0, errors.New("media file ended before its reported size")
		}
		if readErr != nil && readErr != io.EOF {
			return 0, readErr
		}
	}
	after, err := fs.stat(remote)
	if err != nil {
		return 0, err
	}
	if before != after {
		return 0, errors.New("media file changed during copy")
	}
	if err = out.Sync(); err != nil {
		return 0, err
	}
	if err = out.Close(); err != nil {
		return 0, err
	}
	complete = true
	return before.size, nil
}

func run(args []string) error {
	if !(len(args) == 1 && args[0] == "devices" || len(args) == 3 && args[0] == "list" || len(args) == 4 && (args[0] == "export" || args[0] == "mkdir" || args[0] == "import")) {
		return errors.New("expected devices, list UDID PATH, or export UDID PATH DESTINATION")
	}
	mux, err := ios.NewUsbmux()
	if err != nil {
		return errors.New("Apple USB service unavailable. Start usbmuxd on Linux or install Apple Devices on Windows.")
	}
	all, err := mux.Devices()
	if err != nil {
		return err
	}
	encoder := json.NewEncoder(os.Stdout)
	rows := make([]portableDevice, 0)
	var selected ios.Device
	for _, d := range all {
		props := d.Properties()
		if props.ConnectionType != "USB" || props.SerialNumber == "" {
			continue
		}
		id := props.SerialNumber
		if args[0] == "devices" {
			name := "iPhone or iPad"
			if _, e := d.ReadPairRecord(); e == nil {
				if value, err := d.GetValue("", "DeviceName"); err == nil {
					if label, ok := value.(string); ok && label != "" {
						name = label
					}
				}
			}
			rows = append(rows, portableDevice{id, name})
		} else if args[1] == id {
			selected = d
			break
		}
	}
	if args[0] == "devices" {
		return encoder.Encode(rows)
	}
	if selected == nil {
		return errors.New("selected iOS device disconnected")
	}
	if _, err = selected.ReadPairRecord(); err != nil {
		return errors.New("unlock the iPhone or iPad, approve Trust on the device, and reconnect")
	}
	afc, err := selected.AfcService()
	if err != nil {
		return errors.New("could not open the Apple media service. Unlock the device and confirm host trust.")
	}
	fs := media{afc}
	if args[0] == "mkdir" || args[0] == "import" {
		var row entry
		var err error
		if args[0] == "mkdir" {
			row, err = newFolder(fs, args[2], args[3])
		} else {
			row, err = importFile(fs, args[2], args[3])
		}
		if err != nil {
			return err
		}
		return encoder.Encode(row)
	}
	if args[0] == "list" {
		rows, err := list(fs, args[2])
		if err != nil {
			return err
		}
		return encoder.Encode(rows)
	}
	n, err := export(fs, args[2], args[3])
	if err != nil {
		return err
	}
	return encoder.Encode(n)
}
func main() {
	args := os.Args[1:]
	if len(args) == 1 && (args[0] == "--help" || args[0] == "-h") {
		fmt.Println("Apple File Conduit shared media access over trusted USB.\nUsage: omnirecovery-afc devices | list UDID /folder | export UDID /file NEW_LOCAL_FILE | mkdir UDID /parent NAME | import UDID /parent LOCAL_FILE")
		return
	}
	jsonMode := len(args) > 0 && args[0] == "--json"
	if jsonMode {
		args = args[1:]
	}
	if err := run(args); err != nil {
		if jsonMode {
			json.NewEncoder(os.Stdout).Encode(map[string]string{"error": err.Error()})
			return
		}
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}
