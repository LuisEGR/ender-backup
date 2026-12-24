package main

import (
	"bytes"
	"encoding/json"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"testing"
)

// uploadAs uploads and commits one photo as another phone.
func (e *testEnv) backUpAs(device, name, asset, filename string) {
	e.t.Helper()
	q := url.Values{"device_id": {device}, "asset_id": {asset}, "resource": {"photo"}, "filename": {filename}}
	send := func(path string, body []byte) {
		req, _ := http.NewRequest("POST", e.ts.URL+path, bytes.NewReader(body))
		req.Header.Set("Authorization", "Bearer secret")
		req.Header.Set("X-Device-Id", device)
		req.Header.Set("X-Device-Name", name)
		resp, err := http.DefaultClient.Do(req)
		if err != nil {
			e.t.Fatal(err)
		}
		resp.Body.Close()
		if resp.StatusCode != 200 {
			e.t.Fatalf("%s as %s: %d", path, name, resp.StatusCode)
		}
	}
	send("/api/upload?"+q.Encode(), []byte(device+asset))
	body, _ := json.Marshal(commitRequest{DeviceID: device, AssetID: asset, MediaType: "image", Resources: []string{"photo"}})
	send("/api/commit", body)
}

func (e *testEnv) stateDevices() map[string]map[string]any {
	_, state := e.ui("GET", "/ui/state", "", nil, nil)
	out := map[string]map[string]any{}
	list, _ := state["devices"].([]any)
	for _, d := range list {
		m := d.(map[string]any)
		out[m["id"].(string)] = m
	}
	return out
}

func exists(t *testing.T, path string) {
	t.Helper()
	if _, err := os.Stat(path); err != nil {
		t.Fatal(err)
	}
}

// Changing the default folder is for new phones: a phone with backups keeps its folder.
func TestNewDefaultKeepsBackedUpPhones(t *testing.T) {
	e := newTestEnv(t)
	e.backUpAs("dev1", "Old iPhone", "a1", "IMG_0001.JPG")
	newRoot := filepath.Join(t.TempDir(), "New")
	if resp, out := e.ui("POST", "/ui/settings", "application/json", map[string]any{"dest": newRoot}, nil); resp.StatusCode != 200 {
		t.Fatalf("settings: %d %v", resp.StatusCode, out)
	}
	e.backUpAs("dev1", "Old iPhone", "a2", "IMG_0002.JPG")
	e.backUpAs("dev2", "New phone", "b1", "IMG_0003.JPG")
	exists(t, filepath.Join(e.root, "IMG_0002.JPG"))
	exists(t, filepath.Join(newRoot, "IMG_0003.JPG"))

	cfg, _ := LoadConfig(e.srv.cfgPath)
	if cfg.Dest != newRoot || cfg.DeviceDests["dev1"] != e.root || cfg.DeviceDests["dev2"] != "" {
		t.Fatalf("config dest=%s device_dests=%v", cfg.Dest, cfg.DeviceDests)
	}
	devs := e.stateDevices()
	if devs["dev1"]["dest"] != e.root || devs["dev1"]["own_dest"] != true || devs["dev1"]["assets"] != 2.0 {
		t.Fatalf("dev1 = %v", devs["dev1"])
	}
	if devs["dev2"]["dest"] != newRoot || devs["dev2"]["own_dest"] != false {
		t.Fatalf("dev2 = %v", devs["dev2"])
	}

	// Going back to the old folder as the default reuses the one already open.
	if resp, out := e.ui("POST", "/ui/settings", "application/json", map[string]any{"dest": e.root}, nil); resp.StatusCode != 200 {
		t.Fatalf("settings back: %d %v", resp.StatusCode, out)
	}
	e.backUpAs("dev1", "Old iPhone", "a3", "IMG_0004.JPG")
	exists(t, filepath.Join(e.root, "IMG_0004.JPG"))
}

// A phone's own folder gets its files; "use default" sends it back.
func TestPhoneOwnFolder(t *testing.T) {
	e := newTestEnv(t)
	e.backUpAs("dev1", "Phone A", "a1", "A1.JPG")
	e.backUpAs("dev2", "Phone B", "b1", "B1.JPG")
	own := filepath.Join(t.TempDir(), "PhoneB")
	if resp, out := e.ui("POST", "/ui/device-folder", "application/json", map[string]any{"id": "dev2", "dest": own}, nil); resp.StatusCode != 200 {
		t.Fatalf("device-folder: %d %v", resp.StatusCode, out)
	}
	e.backUpAs("dev2", "Phone B", "b2", "B2.JPG")
	e.backUpAs("dev1", "Phone A", "a2", "A2.JPG")
	exists(t, filepath.Join(own, "B2.JPG"))
	exists(t, filepath.Join(e.root, "A2.JPG"))

	// Listed from its new folder right away, with that folder.
	devs := e.stateDevices()
	if devs["dev2"]["dest"] != own || devs["dev2"]["own_dest"] != true || devs["dev2"]["assets"] != 1.0 {
		t.Fatalf("dev2 = %v", devs["dev2"])
	}
	if devs["dev1"]["dest"] != e.root || devs["dev1"]["own_dest"] != false {
		t.Fatalf("dev1 = %v", devs["dev1"])
	}
	// The phone is told about its folder, and its checks are answered from it.
	req, _ := http.NewRequest("GET", e.ts.URL+"/api/info", nil)
	req.Header.Set("Authorization", "Bearer secret")
	req.Header.Set("X-Device-Id", "dev2")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	var info map[string]any
	json.NewDecoder(resp.Body).Decode(&info)
	resp.Body.Close()
	if info["folder"] != own {
		t.Fatalf("info folder = %v, want %v", info["folder"], own)
	}
	cfg, _ := LoadConfig(e.srv.cfgPath)
	if cfg.DeviceDests["dev2"] != own {
		t.Fatalf("device_dests = %v", cfg.DeviceDests)
	}

	// Back to the default: the folder is closed and forgotten.
	if resp, out := e.ui("POST", "/ui/device-folder", "application/json", map[string]any{"id": "dev2", "dest": ""}, nil); resp.StatusCode != 200 {
		t.Fatalf("device-folder default: %d %v", resp.StatusCode, out)
	}
	e.backUpAs("dev2", "Phone B", "b3", "B3.JPG")
	exists(t, filepath.Join(e.root, "B3.JPG"))
	if n := len(e.srv.destinations()); n != 1 {
		t.Fatalf("%d folders open, want 1", n)
	}
	cfg, _ = LoadConfig(e.srv.cfgPath)
	if _, ok := cfg.DeviceDests["dev2"]; ok {
		t.Fatalf("device_dests = %v", cfg.DeviceDests)
	}
}

// Two phones choosing the same folder share one index.
func TestPhonesShareAFolder(t *testing.T) {
	e := newTestEnv(t)
	shared := filepath.Join(t.TempDir(), "Shared")
	for _, dev := range []string{"dev1", "dev2"} {
		if err := e.srv.SetDeviceDestination(dev, shared); err != nil {
			t.Fatal(err)
		}
	}
	if n := len(e.srv.destinations()); n != 2 {
		t.Fatalf("%d folders open, want 2", n)
	}
	e.backUpAs("dev1", "Phone A", "a1", "A1.JPG")
	e.backUpAs("dev2", "Phone B", "b1", "B1.JPG")
	exists(t, filepath.Join(shared, "A1.JPG"))
	exists(t, filepath.Join(shared, "B1.JPG"))
	// Moving one phone away keeps the folder open for the other.
	if err := e.srv.SetDeviceDestination("dev1", ""); err != nil {
		t.Fatal(err)
	}
	e.backUpAs("dev2", "Phone B", "b2", "B2.JPG")
	exists(t, filepath.Join(shared, "B2.JPG"))
}

// A phone's report of its library outlives the server: it's shown after a restart,
// before the phone connects again.
func TestPhoneLibraryKeptAcrossRestart(t *testing.T) {
	e := newTestEnv(t)
	req, _ := http.NewRequest("GET", e.ts.URL+"/api/info", nil)
	req.Header.Set("Authorization", "Bearer secret")
	req.Header.Set("X-Device-Id", "dev1")
	req.Header.Set("X-Device-Name", "Phone A")
	req.Header.Set("X-Library", "40/100")
	req.Header.Set("X-Library-Media", "photos=90,videos=10,photo_bytes=900,video_bytes=9100,done_bytes=500")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	resp.Body.Close()

	// A new server on the same folder (nothing in memory).
	e.srv.activity = activityLog{}
	dev := e.stateDevices()["dev1"]
	phone, _ := dev["phone"].(map[string]any)
	if dev["library_done"] != 40.0 || dev["library_total"] != 100.0 || phone == nil ||
		phone["photos"] != 90.0 || phone["video_bytes"] != 9100.0 || phone["done_bytes"] != 500.0 {
		t.Fatalf("dev1 = %v", dev)
	}
}

// A phone's card counts its items on the computer whoever sent them: two phones in one
// folder, or a reinstalled app, see the photos the other already backed up.
func TestHoldingsCountItemsNotUploader(t *testing.T) {
	e := newTestEnv(t)
	e.uploadAs("devA", "a1", "IMG_0001.HEIC", "1600000000", []byte("same photo"))
	commit, _ := json.Marshal(commitRequest{DeviceID: "devA", AssetID: "a1", MediaType: "image", Resources: []string{"photo"}})
	e.do("POST", "/api/commit", commit, nil)
	e.uploadAs("devA", "a2", "IMG_0002.MOV", "1600000100", []byte("a video of A"))
	commit, _ = json.Marshal(commitRequest{DeviceID: "devA", AssetID: "a2", MediaType: "video", Resources: []string{"photo"}})
	e.do("POST", "/api/commit", commit, nil)

	// Phone B has the same photo (and one the computer doesn't have).
	got := e.checkAssets("devB",
		checkAsset{ID: "b1", CreatedAt: 1600000000, Resources: []ResourceFingerprint{{"IMG_0001.HEIC", int64(len("same photo"))}}},
		checkAsset{ID: "b2", CreatedAt: 1600000200, Resources: []ResourceFingerprint{{"IMG_0003.HEIC", 99}}})
	if len(got) != 1 || got[0] != "b1" {
		t.Fatalf("check = %v", got)
	}
	hb, err := e.srv.dest.store.Holdings("devB")
	if err != nil || hb.Photos != 1 || hb.Videos != 0 || hb.PhotoBytes != int64(len("same photo")) {
		t.Fatalf("B holdings = %+v, %v", hb, err)
	}
	// A counts its own uploads, before any check of its own.
	ha, _ := e.srv.dest.store.Holdings("devA")
	if ha.Photos != 1 || ha.Videos != 1 {
		t.Fatalf("A holdings = %+v", ha)
	}
	// A later check that no longer finds it (file gone) stops counting it.
	os.Remove(filepath.Join(e.root, "IMG_0001.HEIC"))
	e.checkAssets("devB", checkAsset{ID: "b1", CreatedAt: 1600000000, Resources: []ResourceFingerprint{{"IMG_0001.HEIC", int64(len("same photo"))}}})
	if hb, _ := e.srv.dest.store.Holdings("devB"); hb.Photos != 0 {
		t.Fatalf("B holdings after removal = %+v", hb)
	}
}
