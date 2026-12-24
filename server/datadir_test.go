package main

import (
	"os"
	"path/filepath"
	"testing"
)

// A folder backed up by an earlier version keeps its index under the new name.
func TestDataDirMovesLegacyFolder(t *testing.T) {
	root := t.TempDir()
	legacy := filepath.Join(root, legacyDataDirName)
	if err := os.MkdirAll(legacy, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(legacy, "index.db"), []byte("x"), 0o644); err != nil {
		t.Fatal(err)
	}
	dir, err := dataDir(root)
	if err != nil {
		t.Fatal(err)
	}
	if dir != filepath.Join(root, dataDirName) {
		t.Fatalf("dir = %s", dir)
	}
	if _, err := os.Stat(filepath.Join(dir, "index.db")); err != nil {
		t.Fatalf("index not moved: %v", err)
	}
	if _, err := os.Stat(legacy); !os.IsNotExist(err) {
		t.Fatalf("legacy folder still there: %v", err)
	}
}

// The settings saved by an earlier version are found under the new folder name.
func TestSettingsDirMovesLegacyFolder(t *testing.T) {
	base := t.TempDir()
	legacy := filepath.Join(base, legacyConfigDirName)
	if err := os.MkdirAll(legacy, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(legacy, "config.json"), []byte("{}"), 0o644); err != nil {
		t.Fatal(err)
	}
	dir := settingsDir(base)
	if dir != filepath.Join(base, configDirName) {
		t.Fatalf("dir = %s", dir)
	}
	if _, err := os.Stat(filepath.Join(dir, "config.json")); err != nil {
		t.Fatalf("config not moved: %v", err)
	}
}
