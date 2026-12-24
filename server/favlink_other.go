//go:build !windows && !linux

package main

import "errors"

// On macOS favorites are Finder tags (tags_darwin.go) instead of a folder of links.

const (
	favoriteLinks   = false
	favoriteLinkExt = ""
)

func makeFavoriteLinks(jobs []linkJob) []error { return make([]error, len(jobs)) }

func favoriteLinkTarget(link string) (string, error) { return "", errors.ErrUnsupported }
