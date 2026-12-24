package main

import (
	"database/sql"
	"net/http"
	"os"
	"path/filepath"
	"testing"
	"time"
)

// Turning on separate folders is for new phones: one already backing up to the folder keeps
// saving there, and a phone with a folder chosen just for it saves straight into it.
func TestSeparateFoldersOnlyForNewPhones(t *testing.T) {
	e := newTestEnv(t)
	e.backUpAs("old", "iPhone", "a1", "IMG_0001.JPG")
	own := filepath.Join(t.TempDir(), "Own")
	if resp, out := e.ui("POST", "/ui/device-folder", "application/json", map[string]any{"id": "mine", "dest": own}, nil); resp.StatusCode != 200 {
		t.Fatalf("device-folder: %d %v", resp.StatusCode, out)
	}
	e.srv.deviceFolders.Store(true)

	e.backUpAs("old", "iPhone", "a2", "IMG_0002.JPG")
	e.backUpAs("new", "iPhone", "b1", "IMG_0003.JPG")
	e.backUpAs("mine", "Pixel", "c1", "PXL_1.JPG")
	exists(t, filepath.Join(e.root, "IMG_0002.JPG"))
	exists(t, filepath.Join(e.root, "iPhone", "IMG_0003.JPG"))
	exists(t, filepath.Join(own, "PXL_1.JPG"))

	// The phone is told where its files go.
	req, _ := http.NewRequest("GET", e.ts.URL+"/api/info", nil)
	req.Header.Set("Authorization", "Bearer secret")
	req.Header.Set("X-Device-Id", "old")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	resp.Body.Close()
	if devs := e.stateDevices(); devs["old"]["folder"] != "" || devs["new"]["folder"] != "iPhone" {
		t.Fatalf("folders: old=%v new=%v", devs["old"]["folder"], devs["new"]["folder"])
	}
}

// A phone that earlier versions moved into a subfolder although it was backing up to the
// folder itself goes back to it; a phone that always used its subfolder keeps it.
func TestMigrationReturnsOldPhonesToTheFolder(t *testing.T) {
	path := filepath.Join(t.TempDir(), "index.db")
	st, err := OpenStore(path, t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	for _, q := range []string{
		`INSERT INTO devices (id, name, folder, first_seen, last_seen) VALUES ('old', 'iPhone', 'iPhone', 1, 1), ('moto', 'moto', 'moto', 1, 1)`,
		`INSERT INTO files (device_id, asset_id, resource, original_name, rel_path, size, sha256, uploaded_at) VALUES
			('old', 'a1', 'photo', 'IMG_1.JPG', 'IMG_1.JPG', 1, 'x1', 100),
			('old', 'a2', 'photo', 'IMG_2.JPG', 'iPhone/IMG_2.JPG', 1, 'x2', 200),
			('moto', 'b0', 'photo', 'IMG_1.JPG', 'IMG_1.JPG', 1, 'x1', 300),
			('moto', 'b1', 'photo', 'M_1.JPG', 'moto/M_1.JPG', 1, 'x3', 400)`,
	} {
		if _, err := st.db.Exec(q); err != nil {
			t.Fatal(err)
		}
	}
	st.Close()
	if st, err = OpenStore(path, t.TempDir()); err != nil {
		t.Fatal(err)
	}
	defer st.Close()
	// moto's iPhone photo is a match of the iPhone's earlier upload: its own files decide.
	for id, want := range map[string]string{"old": "", "moto": "moto"} {
		got, err := st.DeviceFolder(id, "")
		if err != nil || got != want {
			t.Errorf("DeviceFolder(%s) = %q, %v; want %q", id, got, err, want)
		}
	}
	var raw string
	if err := st.db.QueryRow(`SELECT folder FROM devices WHERE id = 'old'`).Scan(&raw); err != nil && err != sql.ErrNoRows {
		t.Fatal(err)
	}
	if raw != rootFolder {
		t.Fatalf("stored folder %q", raw)
	}
}

// Files earlier versions put in a subfolder for a phone that saves in the folder itself go
// back to the same place in the folder, and the emptied subfolder goes away; another phone's
// subfolder (even with a similar name) stays.
func TestStrayFilesReturnToTheFolder(t *testing.T) {
	e := newTestEnv(t)
	e.backUpAs("old", "iPhone", "a1", "IMG_0001.JPG")
	e.srv.deviceFolders.Store(true)
	e.backUpAs("new", "iPhone", "b1", "IMG_0002.JPG") // gets "iPhone"
	st := e.srv.dest.store
	// What the old version did: the old phone got "iPhone (2)" and saved a file there,
	// in an album folder too.
	stray := filepath.Join(e.root, "iPhone (2)", "WhatsApp")
	if err := os.MkdirAll(stray, 0o755); err != nil {
		t.Fatal(err)
	}
	os.WriteFile(filepath.Join(stray, "IMG_0003.JPG"), []byte("x"), 0o644)
	if _, err := st.db.Exec(`INSERT INTO files (device_id, asset_id, resource, original_name, rel_path, size, sha256, uploaded_at)
		VALUES ('old', 'a3', 'photo', 'IMG_0003.JPG', 'iPhone (2)/WhatsApp/IMG_0003.JPG', 1, 'x3', 9999999999)`); err != nil {
		t.Fatal(err)
	}

	// An older compressed copy the index only knows from the folder scan goes along too.
	os.WriteFile(filepath.Join(stray, "IMG_0003.avif"), []byte("old"), 0o644)
	if _, err := st.db.Exec(`INSERT INTO scanned (rel_path, name, size, mtime, seen) VALUES ('iPhone (2)/WhatsApp/IMG_0003.avif', 'IMG_0003.avif', 3, 0, 1)`); err != nil {
		t.Fatal(err)
	}

	e.srv.gatherAll()
	moved := filepath.Join(e.root, "WhatsApp", "IMG_0003.JPG")
	for i := 0; i < 100; i++ {
		if _, err := os.Stat(moved); err == nil {
			break
		}
		time.Sleep(20 * time.Millisecond)
	}
	exists(t, moved)
	for i := 0; i < 100; i++ {
		if _, err := os.Stat(filepath.Join(e.root, "iPhone (2)")); os.IsNotExist(err) {
			break
		}
		time.Sleep(20 * time.Millisecond)
	}
	exists(t, filepath.Join(e.root, "WhatsApp", "IMG_0003.avif"))
	if _, err := os.Stat(filepath.Join(e.root, "iPhone (2)")); !os.IsNotExist(err) {
		t.Fatalf("emptied subfolder still there: %v", err)
	}
	exists(t, filepath.Join(e.root, "iPhone", "IMG_0002.JPG"))
	var rel string
	st.db.QueryRow(`SELECT rel_path FROM files WHERE asset_id = 'a3'`).Scan(&rel)
	if rel != "WhatsApp/IMG_0003.JPG" {
		t.Fatalf("index says %q", rel)
	}
}
