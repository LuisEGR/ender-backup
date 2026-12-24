package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

// Favorites get a link in the favorites folder that follows the file when it moves and
// goes away when it's unfavorited; links the user made there are left alone.
func TestFavoritesFolder(t *testing.T) {
	if !favoriteLinks {
		t.Skip("favorites are Finder tags here")
	}
	e := newTestEnv(t)
	writeFile(t, filepath.Join(e.root, "IMG_0500.HEIC"), "photo")
	writeFile(t, filepath.Join(e.root, "Trip", "IMG_0500.HEIC"), "other photo, same name")
	d, release := e.srv.use()
	d.StartIndexing(&e.srv.events)
	d.waitIndexed()
	release()

	a := photo("a1", "IMG_0500.HEIC", int64(len("photo")), 0)
	b := photo("a2", "IMG_0500.HEIC", int64(len("other photo, same name")), 0)
	a.Favorite, b.Favorite = fav(true), fav(true)
	e.checkAssets("phone", a, b)

	sync := func() {
		t.Helper()
		d, release := e.srv.use()
		defer release()
		if err := d.store.syncFavoritesFolder(); err != nil {
			t.Fatal(err)
		}
	}
	sync()
	dir := filepath.Join(e.root, favoritesDirNames[systemLanguage()])
	// Shortcuts give long paths; the temporary folder can come as a short one (RUNNER~1).
	root, err := filepath.EvalSymlinks(e.root)
	if err != nil {
		t.Fatal(err)
	}
	links := func() map[string]string { // link name → target, relative to the root
		t.Helper()
		out := map[string]string{}
		entries, _ := os.ReadDir(dir)
		for _, de := range entries {
			target, err := favoriteLinkTarget(filepath.Join(dir, de.Name()))
			if err != nil {
				continue
			}
			if long, err := filepath.EvalSymlinks(target); err == nil {
				target = long
			}
			rel, _ := filepath.Rel(root, target)
			out[de.Name()] = filepath.ToSlash(rel)
		}
		return out
	}
	got := links()
	targets := map[string]bool{}
	for _, tg := range got {
		targets[tg] = true
	}
	if len(got) != 2 || !targets["IMG_0500.HEIC"] || !targets["Trip/IMG_0500.HEIC"] {
		t.Fatalf("links = %v, want one to each photo", got)
	}
	if _, ok := got["IMG_0500 (2).HEIC"+favoriteLinkExt]; !ok {
		t.Fatalf("links = %v, want the second one numbered", got)
	}

	// The user's own file in the folder, and a move of a favorite.
	writeFile(t, filepath.Join(dir, "notes.txt"), "mine")
	d, release = e.srv.use()
	if _, err := d.store.relocate("Trip/IMG_0500.HEIC", "Trips/2026"); err != nil {
		t.Fatal(err)
	}
	release()
	sync()
	if got := links(); !strings.Contains(strings.Join(values(got), ","), "Trips/2026/IMG_0500.HEIC") {
		t.Fatalf("links = %v after the move", got)
	}

	// The folder isn't indexed as photos.
	d, release = e.srv.use()
	d.StartIndexing(&e.srv.events)
	d.waitIndexed()
	var n int
	d.store.db.QueryRow(`SELECT COUNT(*) FROM scanned WHERE rel_path LIKE '★%'`).Scan(&n)
	release()
	if n != 0 {
		t.Fatalf("%d files of the favorites folder indexed", n)
	}

	a.Favorite, b.Favorite = fav(false), fav(false)
	e.checkAssets("phone", a, b)
	sync()
	entries, _ := os.ReadDir(dir)
	if len(entries) != 1 || entries[0].Name() != "notes.txt" {
		t.Fatalf("folder holds %v after unfavoriting, want only the user's file", entries)
	}
}

func values(m map[string]string) []string {
	var out []string
	for _, v := range m {
		out = append(out, v)
	}
	return out
}
