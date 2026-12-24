//go:build !windows

package main

// hideDir: the leading dot already hides it.
func hideDir(path string) error { return nil }
