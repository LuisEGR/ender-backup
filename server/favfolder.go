package main

import (
	"errors"
	"fmt"
	"io/fs"
	"log"
	"os"
	"path"
	"path/filepath"
	"strings"
)

// The favorites folder: where Finder tags don't exist (Windows, Linux), the backup gets a
// "★ Favorites" folder at its root with a shortcut (Windows) or symbolic link (Linux) to
// each favorite. It follows the phone: the folder check adds links for new favorites,
// removes the ones unfavorited or deleted, and repoints them when a file moves or is
// replaced by its compressed copy. Only links it made itself are ever removed.

const favoriteLinksSchema = `
CREATE TABLE IF NOT EXISTS favorite_links (
	rel_path TEXT PRIMARY KEY, -- the favorite
	link     TEXT NOT NULL,    -- the link, relative to the root
	target   TEXT NOT NULL     -- the file it opens (the compressed copy if the original is gone)
);
`

// Folder names by language; an existing folder keeps its name whatever the language.
var favoritesDirNames = map[string]string{"en": "★ Favorites", "es": "★ Favoritos"}

func isFavoritesDir(name string) bool {
	for _, n := range favoritesDirNames {
		if strings.EqualFold(n, name) {
			return true
		}
	}
	return false
}

func (s *Store) favoritesDir() string {
	for _, n := range favoritesDirNames {
		if st, err := os.Stat(filepath.Join(s.root, n)); err == nil && st.IsDir() {
			return n
		}
	}
	if n, ok := favoritesDirNames[systemLanguage()]; ok {
		return n
	}
	return favoritesDirNames["en"]
}

// linkJob is one link to (re)create: both paths absolute.
type linkJob struct{ link, target string }

// syncFavoritesFolder brings the favorites folder in line with the favorites.
func (s *Store) syncFavoritesFolder() error {
	if !favoriteLinks {
		return nil
	}
	// The favorites, without album copies (the photo's own file is enough) and without
	// the video half of a Live Photo whose photo is a favorite too.
	rows, err := s.db.Query(`SELECT rel_path FROM favorites
		WHERE rel_path NOT IN (SELECT rel_path FROM album_copies) ORDER BY rel_path`)
	if err != nil {
		return err
	}
	var favs []string
	for rows.Next() {
		var rel string
		if err := rows.Scan(&rel); err != nil {
			rows.Close()
			return err
		}
		favs = append(favs, rel)
	}
	rows.Close()
	photoStems := map[string]bool{}
	for _, rel := range favs {
		if !isVideoName(rel) {
			photoStems[strings.ToLower(strings.TrimSuffix(rel, path.Ext(rel)))] = true
		}
	}
	want := map[string]string{} // favorite → target
	for _, rel := range favs {
		if isVideoName(rel) && photoStems[strings.ToLower(strings.TrimSuffix(rel, path.Ext(rel)))] {
			continue
		}
		target := s.resolve(rel)
		if st, err := os.Stat(s.abs(target)); err == nil && st.Mode().IsRegular() {
			want[rel] = target
		}
	}

	type link struct{ link, target string }
	have := map[string]link{}
	rows, err = s.db.Query(`SELECT rel_path, link, target FROM favorite_links`)
	if err != nil {
		return err
	}
	for rows.Next() {
		var rel string
		var l link
		if err := rows.Scan(&rel, &l.link, &l.target); err != nil {
			rows.Close()
			return err
		}
		have[rel] = l
	}
	rows.Close()

	removed := 0
	for rel, l := range have {
		if target, ok := want[rel]; ok && target == l.target {
			continue
		}
		if err := os.Remove(s.abs(l.link)); err != nil && !errors.Is(err, os.ErrNotExist) {
			log.Printf("favorites folder: %v", err)
			continue
		}
		s.db.Exec(`DELETE FROM favorite_links WHERE rel_path = ?`, rel)
		delete(have, rel)
		if _, ok := want[rel]; !ok {
			removed++
		}
	}

	dir := s.favoritesDir()
	taken := map[string]bool{}
	for _, l := range have {
		taken[strings.ToLower(l.link)] = true
	}
	var jobs []linkJob
	var rels, links []string
	for _, rel := range favs {
		target, ok := want[rel]
		if !ok {
			continue
		}
		if l, ok := have[rel]; ok {
			if _, err := os.Lstat(s.abs(l.link)); err == nil {
				continue
			}
			// Deleted by hand: made again, under the same name.
			jobs, rels, links = append(jobs, linkJob{s.abs(l.link), s.abs(target)}), append(rels, rel), append(links, l.link)
			continue
		}
		name := s.freeLinkName(dir, path.Base(target), taken)
		taken[strings.ToLower(name)] = true
		jobs, rels, links = append(jobs, linkJob{s.abs(name), s.abs(target)}), append(rels, rel), append(links, name)
	}
	if len(jobs) > 0 {
		if err := os.MkdirAll(s.abs(dir), 0o755); err != nil {
			return err
		}
	}
	added := 0
	for i, err := range makeFavoriteLinks(jobs) {
		if err != nil {
			log.Printf("favorites folder: %s: %v", links[i], err)
			continue
		}
		s.db.Exec(`INSERT OR REPLACE INTO favorite_links (rel_path, link, target) VALUES (?, ?, ?)`,
			rels[i], links[i], want[rels[i]])
		added++
	}
	if len(want) == 0 {
		os.Remove(s.abs(dir)) // only goes if empty
	}
	if added > 0 || removed > 0 {
		log.Printf("favorites folder %s: %d added, %d removed", s.abs(dir), added, removed)
	}
	return nil
}

// freeLinkName returns <dir>/<name><ext>, or "<dir>/<stem> (N).<ext><ext>" if taken.
func (s *Store) freeLinkName(dir, name string, taken map[string]bool) string {
	ext := path.Ext(name)
	stem := strings.TrimSuffix(name, ext)
	for i := 1; ; i++ {
		n := name
		if i > 1 {
			n = fmt.Sprintf("%s (%d)%s", stem, i, ext)
		}
		rel := path.Join(dir, n+favoriteLinkExt)
		if taken[strings.ToLower(rel)] {
			continue
		}
		if _, err := os.Lstat(s.abs(rel)); errors.Is(err, fs.ErrNotExist) {
			return rel
		}
	}
}

func isVideoName(name string) bool {
	switch strings.ToLower(path.Ext(name)) {
	case ".mov", ".mp4", ".m4v":
		return true
	}
	return false
}
