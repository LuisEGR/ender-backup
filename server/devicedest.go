package main

import (
	"fmt"
	"net/http"
	"path/filepath"
	"sort"
	"strings"
	"time"
)

// Each phone can save to a folder of its own; phones without one save to the default
// folder (s.dest), which is also where new phones go. Phones that share a folder share
// its Destination (one index per folder). Changing the default folder leaves phones that
// already have backups where they are: they're given the old folder as their own.

type deviceDests struct {
	own     map[string]*Destination // phone ID → its own folder (open)
	pending map[string]string       // phone ID → its folder, whose drive isn't connected (it saves to the default meanwhile)
	extra   map[string]*Destination // folders other than the default in use, by destKey
}

func destKey(root string) string { return strings.ToLower(filepath.Clean(root)) }

// useDevice is use() for a phone: its own folder, or the default one.
func (s *Server) useDevice(device string) (d *Destination, release func()) {
	s.mu.RLock()
	if d := s.devs.own[device]; d != nil {
		return d, s.mu.RUnlock
	}
	return s.dest, s.mu.RUnlock
}

// destinations lists every folder in use, the default first.
func (s *Server) destinations() []*Destination {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := []*Destination{s.dest}
	keys := make([]string, 0, len(s.devs.extra))
	for k := range s.devs.extra {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	for _, k := range keys {
		if d := s.devs.extra[k]; d != s.dest {
			out = append(out, d)
		}
	}
	return out
}

// startDestination runs a newly opened folder's background work.
func (s *Server) startDestination(d *Destination) {
	d.StartIndexing(&s.events)
	d.ProbeDrive(&s.events)
	d.StartConverter(s.compressSettings, &s.events)
	d.StartWatching(30 * time.Second)
}

// referencedLocked reports whether a phone saves to d (s.mu held).
func (s *Server) referencedLocked(d *Destination) bool {
	for _, o := range s.devs.own {
		if o == d {
			return true
		}
	}
	return false
}

// unusedLocked removes and returns the extra folders no phone saves to any more (s.mu held).
func (s *Server) unusedLocked() []*Destination {
	var out []*Destination
	for k, d := range s.devs.extra {
		if d == s.dest {
			delete(s.devs.extra, k)
			continue
		}
		if !s.referencedLocked(d) {
			delete(s.devs.extra, k)
			out = append(out, d)
		}
	}
	return out
}

// SetDeviceDestination makes a phone save to root; "" (or the default folder) makes it
// follow the default folder again. A folder on a drive that isn't connected is waited for.
func (s *Server) SetDeviceDestination(device, root string) error {
	if root != "" {
		abs, err := filepath.Abs(root)
		if err != nil {
			return err
		}
		root = abs
	}
	var opened *Destination
	s.mu.Lock()
	if s.devs.own == nil {
		s.devs.own, s.devs.pending, s.devs.extra = map[string]*Destination{}, map[string]string{}, map[string]*Destination{}
	}
	delete(s.devs.pending, device)
	switch {
	case root == "", samePath(root, s.dest.root) && s.preferredDest == "",
		s.preferredDest != "" && samePath(root, s.preferredDest):
		delete(s.devs.own, device)
	case samePath(root, s.dest.root):
		s.devs.own[device] = s.dest
	case s.devs.extra[destKey(root)] != nil:
		s.devs.own[device] = s.devs.extra[destKey(root)]
	default:
		d, err := OpenDestination(root)
		if err == errDriveMissing {
			delete(s.devs.own, device)
			s.devs.pending[device] = root
			break
		}
		if err != nil {
			s.mu.Unlock()
			return err
		}
		s.devs.extra[destKey(root)] = d
		s.devs.own[device] = d
		opened = d
	}
	unused := s.unusedLocked()
	s.mu.Unlock()
	if opened != nil {
		s.startDestination(opened)
	}
	for _, d := range unused {
		d.Close()
	}
	return nil
}

// deviceFolderSetting is a phone's own folder ("" when it follows the default) and,
// while that folder's drive isn't connected, why it saves to the default instead.
func (s *Server) deviceFolderSetting(device string) (root, warning string) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	if p := s.devs.pending[device]; p != "" {
		return p, fmt.Sprintf("Can't use %s: %v. Saving to %s until it's available again.", p, errDriveMissing, s.dest.root)
	}
	if d := s.devs.own[device]; d != nil {
		return d.root, ""
	}
	return "", ""
}

// pinBackedUpPhones gives phones with backups in the default folder that folder as their
// own, before the default changes, so they keep saving where their photos are.
func (s *Server) pinBackedUpPhones() (map[string]string, error) {
	d, release := s.use()
	stats, err := d.store.Stats()
	release()
	if err != nil {
		return nil, err
	}
	preferred, _ := s.fallbackState() // the default is a stand-in while the chosen folder's drive is away
	pinned := map[string]string{}
	for _, st := range stats {
		if st.Assets == 0 && st.Files == 0 {
			continue
		}
		if own, _ := s.deviceFolderSetting(st.ID); own != "" {
			continue
		}
		s.mu.Lock()
		if s.devs.own == nil {
			s.devs.own, s.devs.pending, s.devs.extra = map[string]*Destination{}, map[string]string{}, map[string]*Destination{}
		}
		if preferred != "" {
			s.devs.pending[st.ID] = preferred
			pinned[st.ID] = preferred
		} else {
			s.devs.own[st.ID] = s.dest
			pinned[st.ID] = s.dest.root
		}
		s.mu.Unlock()
	}
	return pinned, nil
}

// retryPendingDevices opens phones' folders whose drive has been connected.
func (s *Server) retryPendingDevices() {
	s.mu.RLock()
	waiting := map[string]string{}
	for dev, root := range s.devs.pending {
		waiting[dev] = root
	}
	s.mu.RUnlock()
	for dev, root := range waiting {
		if mountMissing(root) {
			continue
		}
		if err := s.SetDeviceDestination(dev, root); err == nil {
			s.events.add("%s is available again — saving there", root)
		}
	}
}

// handleDeviceFolder sets one phone's folder from the settings page.
func (s *Server) handleDeviceFolder(w http.ResponseWriter, r *http.Request) {
	var req struct {
		ID   string `json:"id"`
		Dest string `json:"dest"` // "" follows the default folder
	}
	if !readJSON(w, r, &req) {
		return
	}
	if req.ID == "" {
		writeError(w, http.StatusBadRequest, "id required")
		return
	}
	dest, err := expandHome(strings.TrimSpace(req.Dest))
	if err != nil {
		writeError(w, http.StatusBadRequest, err.Error())
		return
	}
	// The phone's name, so it's listed in the new folder right away.
	name := ""
	before, release := s.useDevice(req.ID)
	if stats, err := before.store.Stats(); err == nil {
		for _, st := range stats {
			if st.ID == req.ID {
				name = st.Name
			}
		}
	}
	release()
	if err := s.SetDeviceDestination(req.ID, dest); err != nil {
		writeError(w, http.StatusBadRequest, "can't use that folder: "+err.Error())
		return
	}
	own, _ := s.deviceFolderSetting(req.ID)
	after, release := s.useDevice(req.ID)
	if name != "" {
		after.store.TouchDevice(req.ID, name)
	}
	where := after.root
	release()
	label := name
	if label == "" {
		label = "A phone"
	}
	s.events.add("%s now saves to %s", label, where)
	if err := s.updateConfig(func(c *Config) {
		if own == "" {
			delete(c.DeviceDests, req.ID)
			return
		}
		if c.DeviceDests == nil {
			c.DeviceDests = map[string]string{}
		}
		c.DeviceDests[req.ID] = own
	}); err != nil {
		writeError(w, http.StatusInternalServerError, "changed for this session, but saving the settings failed: "+err.Error())
		return
	}
	writeJSON(w, map[string]any{"ok": true})
}
