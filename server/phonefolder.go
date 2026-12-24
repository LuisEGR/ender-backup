package main

import (
	"errors"
	"os"
	"path"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
)

// Where each phone's files go inside a folder, with "Separate folder for each phone" on:
// a subfolder named after a phone new to the folder, the folder itself for one that was
// already backing up there or that has the folder to itself (see Store.DeviceFolder).

// phoneSubfolder is where in d a phone's new files go: a folder of its own when separate
// folders are on (Store.DeviceFolder), or d itself. A phone with a folder chosen just for it
// saves straight into it: that folder already is its own.
func (s *Server) phoneSubfolder(d *Destination, device, name string) (string, error) {
	if device == "" || !s.deviceFolders.Load() {
		return "", nil
	}
	s.mu.RLock()
	own := s.devs.own[device] == d
	s.mu.RUnlock()
	sub := ""
	if !own {
		var err error
		if sub, err = d.store.DeviceFolder(device, name); err != nil {
			return "", err
		}
	}
	if sub == "" {
		s.gatherToRoot(d, device, name)
	}
	return sub, nil
}

// gatherToRoot brings back, once per run, the files that earlier versions put in a
// subfolder for a phone that saves in the folder itself.
func (s *Server) gatherToRoot(d *Destination, device, name string) {
	if _, done := s.gathered.LoadOrStore(d.root+"\x00"+device, true); done {
		return
	}
	go func() {
		moved, folders, err := d.store.moveToRoot(device, name)
		switch {
		case err != nil:
			s.events.add("Moving %s's files out of %s: %v", name, strings.Join(folders, ", "), err)
		case moved > 0:
			s.events.add("Moved %d of %s's files from %s to %s", moved, name, strings.Join(folders, ", "), d.root)
		}
	}()
}

// gatherAll runs gatherToRoot for every phone that saves in its folder itself.
func (s *Server) gatherAll() {
	if !s.deviceFolders.Load() {
		return
	}
	for _, d := range s.destinations() {
		stats, err := d.store.Stats()
		if err != nil {
			continue
		}
		for _, st := range stats {
			if st.Files > 0 || st.Folder != "" {
				s.phoneSubfolder(d, st.ID, st.Name)
			}
		}
	}
}

// moveToRoot moves the files a phone sent into a subfolder named after it ("iPhone",
// "iPhone (2)", or the folder recorded for it) to the same place in the folder itself,
// with their compressed and album copies and anything else left in that subfolder, and
// removes the subfolders left empty. Another phone's subfolder stays as it is.
func (s *Store) moveToRoot(device, name string) (moved int, folders []string, err error) {
	var stored string
	s.db.QueryRow(`SELECT folder FROM devices WHERE id = ?`, device).Scan(&stored)
	named := regexp.MustCompile(`^` + regexp.QuoteMeta(sanitizeFilename(name)) + `( \(\d+\))?$`)
	others := map[string]bool{}
	rows, err := s.db.Query(`SELECT lower(folder) FROM devices WHERE id <> ? AND folder NOT IN ('', '/')`, device)
	if err != nil {
		return 0, nil, err
	}
	for rows.Next() {
		var f string
		rows.Scan(&f)
		others[f] = true
	}
	rows.Close()
	isOld := func(dir string) bool {
		if others[strings.ToLower(dir)] {
			return false
		}
		return (stored != "" && stored != rootFolder && strings.EqualFold(dir, stored)) || (name != "" && named.MatchString(dir))
	}

	// The phone's own files (not matches of files another phone sent first).
	rows, err = s.db.Query(`SELECT DISTINCT f.rel_path FROM files f WHERE f.device_id = ? AND f.rel_path LIKE '%/%'
		AND NOT EXISTS (SELECT 1 FROM files o WHERE o.rel_path = f.rel_path AND o.device_id <> f.device_id AND o.uploaded_at < f.uploaded_at)`, device)
	if err != nil {
		return 0, nil, err
	}
	var paths []string
	for rows.Next() {
		var rel string
		rows.Scan(&rel)
		paths = append(paths, rel)
	}
	rows.Close()
	seen := map[string]bool{}
	if stored != "" && stored != rootFolder && !others[strings.ToLower(stored)] {
		seen[stored] = true
	}
	for _, rel := range paths {
		dir, rest, _ := strings.Cut(rel, "/")
		if !isOld(dir) {
			continue
		}
		seen[dir] = true
		if _, err := s.relocate(rel, inFolder(rest)); err != nil {
			return moved, sorted(seen), err
		}
		moved++
	}
	// Then whatever else is still in the old subfolder: album copies of those files, and
	// files found there (e.g. older compressed copies), so the subfolder goes away. Names
	// already taken get a number; nothing is overwritten.
	for dir := range seen {
		rows, err := s.db.Query(`SELECT rel_path FROM album_copies WHERE lower(substr(rel_path, 1, ?)) = lower(?)
			UNION SELECT rel_path FROM scanned WHERE lower(substr(rel_path, 1, ?)) = lower(?)`, len(dir)+1, dir+"/", len(dir)+1, dir+"/")
		if err != nil {
			return moved, sorted(seen), err
		}
		var copies []string
		for rows.Next() {
			var rel string
			rows.Scan(&rel)
			copies = append(copies, rel)
		}
		rows.Close()
		for _, rel := range copies {
			_, rest, _ := strings.Cut(rel, "/")
			if _, err := s.relocate(rel, inFolder(rest)); err != nil {
				return moved, sorted(seen), err
			}
		}
		removeEmptyDirs(filepath.Join(s.root, filepath.FromSlash(dir)))
	}
	return moved, sorted(seen), nil
}

// inFolder is the folder part of a path inside the destination ("" for its top).
func inFolder(rel string) string {
	if d := path.Dir(rel); d != "." {
		return d
	}
	return ""
}

// removeEmptyDirs removes dir and the folders inside it that hold nothing.
func removeEmptyDirs(dir string) {
	entries, err := os.ReadDir(dir)
	if err != nil {
		return
	}
	for _, e := range entries {
		if e.IsDir() {
			removeEmptyDirs(filepath.Join(dir, e.Name()))
		}
	}
	if err := os.Remove(dir); err != nil && !errors.Is(err, os.ErrNotExist) {
		return // not empty
	}
}

func sorted(set map[string]bool) []string {
	out := make([]string, 0, len(set))
	for k := range set {
		out = append(out, k)
	}
	sort.Strings(out)
	return out
}
