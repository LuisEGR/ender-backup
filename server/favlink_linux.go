package main

import (
	"os"
	"path/filepath"
)

// Favorites are relative symbolic links, so they survive the drive being mounted elsewhere.

const (
	favoriteLinks   = true
	favoriteLinkExt = ""
)

func makeFavoriteLinks(jobs []linkJob) []error {
	errs := make([]error, len(jobs))
	for i, j := range jobs {
		rel, err := filepath.Rel(filepath.Dir(j.link), j.target)
		if err != nil {
			errs[i] = err
			continue
		}
		os.Remove(j.link)
		errs[i] = os.Symlink(rel, j.link)
	}
	return errs
}

func favoriteLinkTarget(link string) (string, error) {
	t, err := os.Readlink(link)
	if err != nil {
		return "", err
	}
	return filepath.Join(filepath.Dir(link), t), nil
}
