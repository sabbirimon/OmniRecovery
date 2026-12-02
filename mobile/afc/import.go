package main

import (
	"bytes"
	"crypto/rand"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"os"
	"path"
	"path/filepath"

	ios "github.com/electricbubble/gidevice"
)

type writableMedia interface {
	filesystem
	mkdir(string) error
	create(string) (io.WriteCloser, error)
	link(string, string) error
	remove(string) error
}

func (m media) mkdir(p string) error { return m.client.Mkdir(p) }
func (m media) create(p string) (io.WriteCloser, error) {
	return m.client.Open(p, ios.AfcFileModeWrOnly)
}
func (m media) link(a, b string) error { return m.client.Link(a, b, ios.AfcLinkTypeHardLink) }
func (m media) remove(p string) error  { return m.client.Remove(p) }

func ensureAbsent(fs filesystem, parent, name string) error {
	names, err := fs.names(parent)
	if err != nil {
		return err
	}
	for _, other := range names {
		if other == name {
			return errors.New("an item with that name already exists")
		}
	}
	return nil
}
func newFolder(fs writableMedia, parent, name string) (entry, error) {
	if !validPath(parent) || !component(name) || len(name) > 255 {
		return entry{}, errors.New("choose a valid folder name")
	}
	if err := ensureAbsent(fs, parent, name); err != nil {
		return entry{}, err
	}
	p := path.Join(parent, name)
	if err := fs.mkdir(p); err != nil {
		return entry{}, err
	}
	return entry{ID: p, Name: name, Directory: true}, nil
}

// The client library may return -1 with an error. Normalize its read count before feeding Go's io helpers.
type standardReader struct{ r io.Reader }

func (s standardReader) Read(b []byte) (int, error) {
	n, e := s.r.Read(b)
	if n < 0 || n > len(b) {
		if e == nil {
			e = io.ErrUnexpectedEOF
		}
		return 0, e
	}
	if n == 0 && e == nil {
		return 0, io.ErrNoProgress
	}
	return n, e
}
func importFile(fs writableMedia, parent, source string) (result entry, err error) {
	name := filepath.Base(source)
	if !validPath(parent) || !component(name) || len(name) > 255 {
		return entry{}, errors.New("choose a local file with a valid media filename")
	}
	stat, err := os.Lstat(source)
	if err != nil {
		return entry{}, err
	}
	if !stat.Mode().IsRegular() {
		return entry{}, errors.New("choose a regular local file")
	}
	in, err := os.Open(source)
	if err != nil {
		return entry{}, err
	}
	defer in.Close()
	current, err := in.Stat()
	if err != nil || !os.SameFile(stat, current) {
		return entry{}, errors.New("local source changed before copy")
	}
	if err = ensureAbsent(fs, parent, name); err != nil {
		return entry{}, err
	}
	token := make([]byte, 16)
	if _, err = rand.Read(token); err != nil {
		return entry{}, err
	}
	staging, err := newFolder(fs, parent, "OmniRecovery Import "+hex.EncodeToString(token))
	if err != nil {
		return entry{}, err
	}
	file := path.Join(staging.ID, name)
	keep := false
	defer func() {
		if !keep {
			_ = fs.remove(file)
			_ = fs.remove(staging.ID)
		}
	}()
	out, err := fs.create(file)
	if err != nil {
		return entry{}, err
	}
	expected := sha256.New()
	written, copyErr := io.CopyBuffer(io.MultiWriter(out, expected), io.LimitReader(in, current.Size()), make([]byte, 64*1024))
	closeErr := out.Close()
	if copyErr != nil {
		return entry{}, copyErr
	}
	if closeErr != nil {
		return entry{}, closeErr
	}
	if written != current.Size() {
		return entry{}, io.ErrUnexpectedEOF
	}
	currentAfter, err := in.Stat()
	if err != nil || currentAfter.Size() != current.Size() || currentAfter.ModTime() != current.ModTime() {
		return entry{}, errors.New("local source changed during import")
	}
	remoteStat, err := fs.stat(file)
	if err != nil || remoteStat.directory || remoteStat.size != written {
		return entry{}, errors.New("imported size did not match local file")
	}
	reader, err := fs.open(file)
	if err != nil {
		return entry{}, err
	}
	actual := sha256.New()
	_, err = io.CopyN(actual, standardReader{reader}, written)
	closeErr = reader.Close()
	if err != nil {
		return entry{}, err
	}
	if closeErr != nil {
		return entry{}, closeErr
	}
	if !bytes.Equal(expected.Sum(nil), actual.Sum(nil)) {
		return entry{}, errors.New("imported file SHA-256 did not match source")
	}
	target := path.Join(parent, name)
	if err = fs.link(file, target); err == nil {
		return entry{ID: target, Name: name, Size: &written}, nil
	}
	// Many iOS versions disallow hard links. Keep the verified file in its exclusively created folder instead of renaming over a potential existing item.
	cause := err
	for errors.Unwrap(cause) != nil {
		cause = errors.Unwrap(cause)
	}
	if cause.Error() != "OperationNotSupported" && cause.Error() != "PermDenied" && cause.Error() != "UnknownError" {
		return entry{}, fmt.Errorf("publish import: %w", err)
	}
	if err = ensureAbsent(fs, parent, name); err != nil {
		return entry{}, err
	}
	keep = true
	return entry{ID: file, Name: name, Size: &written}, nil
}
