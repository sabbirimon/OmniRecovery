package main

import (
	"bytes"
	"crypto/sha256"
	"errors"
	"io"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Only synthetic temporary directories implement this AFC fixture.
type localMedia struct {
	base        string
	denyLink    bool
	shortRead   bool
	corruptRead bool
}

func (f localMedia) local(p string) string {
	return filepath.Join(f.base, filepath.FromSlash(strings.TrimPrefix(p, "/")))
}
func (f localMedia) names(p string) ([]string, error) {
	rows, e := os.ReadDir(f.local(p))
	if e != nil {
		return nil, e
	}
	names := []string{".", ".."}
	for _, v := range rows {
		names = append(names, v.Name())
	}
	return names, nil
}
func (f localMedia) stat(p string) (fileInfo, error) {
	i, e := os.Stat(f.local(p))
	if e != nil {
		return fileInfo{}, e
	}
	return fileInfo{i.IsDir(), i.Size(), i.ModTime()}, nil
}
func (f localMedia) open(p string) (io.ReadCloser, error) {
	if f.shortRead {
		return io.NopCloser(strings.NewReader("")), nil
	}
	if f.corruptRead {
		b, e := os.ReadFile(f.local(p))
		if e != nil {
			return nil, e
		}
		b[0] ^= 255
		return io.NopCloser(bytes.NewReader(b)), nil
	}
	return os.Open(f.local(p))
}
func (f localMedia) mkdir(p string) error { return os.Mkdir(f.local(p), 0700) }
func (f localMedia) create(p string) (io.WriteCloser, error) {
	return os.OpenFile(f.local(p), os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0600)
}
func (f localMedia) link(a, b string) error {
	if f.denyLink {
		return errors.New("OperationNotSupported")
	}
	return os.Link(f.local(a), f.local(b))
}
func (f localMedia) remove(p string) error { return os.Remove(f.local(p)) }
func TestMediaFiles(t *testing.T) {
	f := localMedia{base: t.TempDir()}
	d, e := newFolder(f, "/", "DCIM")
	if e != nil || !d.Directory {
		t.Fatal(e)
	}
	if _, e = newFolder(f, "/", "DCIM"); e == nil {
		t.Fatal("accepted duplicate folder")
	}
	if _, e = newFolder(f, "/", ".."); e == nil {
		t.Fatal("accepted traversal")
	}
	machine := t.TempDir()
	in := filepath.Join(machine, "vacation 📷.jpg")
	data := bytes.Repeat([]byte("synthetic media\n"), 10000)
	if e = os.WriteFile(in, data, 0600); e != nil {
		t.Fatal(e)
	}
	r, e := importFile(f, d.ID, in)
	if e != nil || r.ID != "/DCIM/vacation 📷.jpg" || *r.Size != int64(len(data)) {
		t.Fatalf("wrong import: %#v %v", r, e)
	}
	if _, e = importFile(f, d.ID, in); e == nil {
		t.Fatal("accepted duplicate file")
	}
	rows, e := list(f, "/DCIM")
	if e != nil || len(rows) != 1 || rows[0].ID != r.ID {
		t.Fatalf("wrong listing: %v %v", rows, e)
	}
	out := filepath.Join(machine, "copy.jpg")
	if n, e := export(f, r.ID, out); e != nil || n != int64(len(data)) {
		t.Fatalf("export: %v %d", e, n)
	}
	got, e := os.ReadFile(out)
	if e != nil || sha256.Sum256(got) != sha256.Sum256(data) {
		t.Fatalf("bytes changed: %v", e)
	}
	if _, e = export(f, r.ID, out); e == nil {
		t.Fatal("overwrote local file")
	}
	f.shortRead = true
	partial := filepath.Join(machine, "partial")
	if _, e = export(f, r.ID, partial); e == nil {
		t.Fatal("short export succeeded")
	}
	if _, e = os.Stat(partial); !os.IsNotExist(e) {
		t.Fatal("left partial copy")
	}
	if _, e = list(f, "/../private"); e == nil {
		t.Fatal("accepted traversal")
	}
}
func TestImportFallbackAndVerification(t *testing.T) {
	f := localMedia{base: t.TempDir(), denyLink: true}
	file := filepath.Join(t.TempDir(), "file.txt")
	if e := os.WriteFile(file, []byte("fixture"), 0600); e != nil {
		t.Fatal(e)
	}
	r, e := importFile(f, "/", file)
	if e != nil || !strings.HasPrefix(r.ID, "/OmniRecovery Import ") || !strings.HasSuffix(r.ID, "/file.txt") {
		t.Fatalf("unsafe fallback: %v %v", r, e)
	}
	if _, e = os.Stat(f.local("/file.txt")); !os.IsNotExist(e) {
		t.Fatal("unexpected output")
	}
	f.base = t.TempDir()
	f.corruptRead = true
	if _, e = importFile(f, "/", file); e == nil {
		t.Fatal("accepted corrupted copy")
	}
	rows, e := os.ReadDir(f.base)
	if e != nil || len(rows) != 0 {
		t.Fatal("left corrupt output")
	}
}
