package main

import (
	"encoding/json"
	"io"
	"net/http"
	"strconv"
	"strings"
	"sync"
	"time"
)

// deviceActivity is what each phone is doing right now, for the settings page's
// overview. It lives in memory only: after a restart it fills in as phones reconnect.
type deviceActivity struct {
	lastRequest  time.Time
	lastUpload   time.Time
	sessionStart time.Time
	current      string // file name of the last upload (or the one arriving)
	receiving    int    // uploads in progress
	inFlight     int64  // bytes of them received so far
	sessionItems int
	sessionBytes int64
	// The phone's own count of its library (X-Library: "done/total"), from app
	// versions that send it.
	libDone, libTotal int
	libAt             time.Time
	// Photos and videos on the phone (X-Library-Media), from app versions that send it.
	libMedia *phoneMedia
}

// phoneMedia is what's on a phone by kind; the sizes are nil from app versions that
// only send counts.
type phoneMedia struct {
	Photos     int    `json:"photos"`
	Videos     int    `json:"videos"`
	PhotoBytes *int64 `json:"photo_bytes,omitempty"`
	VideoBytes *int64 `json:"video_bytes,omitempty"`
	DoneBytes  *int64 `json:"done_bytes,omitempty"` // how much of it (by size) is backed up
}

// A pause longer than this between uploads starts a new backup session.
const sessionGap = 10 * time.Minute

type activityLog struct {
	mu sync.Mutex
	m  map[string]*deviceActivity
}

func (a *activityLog) get(device string) *deviceActivity {
	if a.m == nil {
		a.m = map[string]*deviceActivity{}
	}
	d := a.m[device]
	if d == nil {
		d = &deviceActivity{}
		a.m[device] = d
	}
	return d
}

// phoneLibrary is a phone's report of its library, kept in the index (Store.SaveLibrary)
// so it can be shown while the phone is away.
type phoneLibrary struct {
	Done  int         `json:"done"`
	Total int         `json:"total"`
	At    int64       `json:"at"` // unix time of the report
	Phone *phoneMedia `json:"phone,omitempty"`
}

// request records any authenticated request from a phone. It returns the phone's library
// report when it changed, to be saved.
func (a *activityLog) request(r *http.Request, now time.Time) (changed *phoneLibrary) {
	device := r.Header.Get("X-Device-Id")
	if device == "" {
		return nil
	}
	a.mu.Lock()
	defer a.mu.Unlock()
	d := a.get(device)
	d.lastRequest = now
	before := d.library()
	if done, total, ok := parseLibrary(r.Header.Get("X-Library")); ok {
		d.libDone, d.libTotal, d.libAt = done, total, now
	}
	if m, ok := parseLibraryMedia(r.Header.Get("X-Library-Media")); ok {
		d.libMedia = &m
	}
	after := d.library()
	if after.Total == 0 && after.Phone == nil {
		return nil
	}
	if a, b := before, after; a.Done == b.Done && a.Total == b.Total && samePhoneMedia(a.Phone, b.Phone) {
		return nil
	}
	return &after
}

func (d *deviceActivity) library() phoneLibrary {
	l := phoneLibrary{Done: d.libDone, Total: d.libTotal, At: d.libAt.Unix()}
	if d.libMedia != nil {
		m := *d.libMedia
		l.Phone = &m
	}
	return l
}

func samePhoneMedia(a, b *phoneMedia) bool {
	if a == nil || b == nil {
		return a == b
	}
	eq := func(x, y *int64) bool { return (x == nil && y == nil) || (x != nil && y != nil && *x == *y) }
	return a.Photos == b.Photos && a.Videos == b.Videos && eq(a.PhotoBytes, b.PhotoBytes) && eq(a.VideoBytes, b.VideoBytes) &&
		eq(a.DoneBytes, b.DoneBytes)
}

// withSaved fills in what this server hasn't heard from the phone since it started from
// its last saved report.
func (st deviceStatus) withSaved(saved string) deviceStatus {
	if saved == "" || (st.LibraryTotal > 0 && st.Phone != nil) {
		return st
	}
	var l phoneLibrary
	if json.Unmarshal([]byte(saved), &l) != nil {
		return st
	}
	if st.LibraryTotal == 0 && l.Total > 0 {
		st.LibraryDone, st.LibraryTotal, st.LibraryAt = l.Done, l.Total, l.At
	}
	if st.Phone == nil {
		st.Phone = l.Phone
	}
	return st
}

// parseLibraryMedia reads "photos=N,videos=M[,photo_bytes=…,video_bytes=…]" (keys in
// any order; others ignored).
func parseLibraryMedia(v string) (m phoneMedia, ok bool) {
	seen := 0
	for _, part := range strings.Split(v, ",") {
		k, val, found := strings.Cut(strings.TrimSpace(part), "=")
		n, err := strconv.ParseInt(strings.TrimSpace(val), 10, 64)
		if !found || err != nil || n < 0 {
			continue
		}
		switch k {
		case "photos":
			m.Photos, seen = int(n), seen|1
		case "videos":
			m.Videos, seen = int(n), seen|2
		case "photo_bytes":
			m.PhotoBytes = &n
		case "video_bytes":
			b := n
			m.VideoBytes = &b
		case "done_bytes":
			b := n
			m.DoneBytes = &b
		}
	}
	return m, seen == 3
}

func parseLibrary(v string) (done, total int, ok bool) {
	a, b, found := strings.Cut(v, "/")
	if !found {
		return 0, 0, false
	}
	done, err1 := strconv.Atoi(strings.TrimSpace(a))
	total, err2 := strconv.Atoi(strings.TrimSpace(b))
	if err1 != nil || err2 != nil || total < 0 || done < 0 || done > total {
		return 0, 0, false
	}
	return done, total, true
}

// receiving marks a file arriving (a large video takes minutes). Writes to the returned
// writer count its bytes as they arrive; call done when it's over.
func (a *activityLog) receiving(device, name string, now time.Time) (counter io.Writer, done func()) {
	a.mu.Lock()
	d := a.get(device)
	d.receiving++
	d.current, d.lastRequest = name, now
	a.mu.Unlock()
	c := &arrivalCounter{a: a, d: d}
	return c, func() {
		a.mu.Lock()
		d.receiving--
		d.inFlight -= c.n
		a.mu.Unlock()
	}
}

type arrivalCounter struct {
	a *activityLog
	d *deviceActivity
	n int64
}

func (c *arrivalCounter) Write(p []byte) (int, error) {
	c.a.mu.Lock()
	c.n += int64(len(p))
	c.d.inFlight += int64(len(p))
	c.d.lastRequest = time.Now()
	c.a.mu.Unlock()
	return len(p), nil
}

// upload records a received file.
func (a *activityLog) upload(device, name string, size int64, now time.Time) {
	a.mu.Lock()
	defer a.mu.Unlock()
	d := a.get(device)
	if now.Sub(d.lastUpload) > sessionGap {
		d.sessionStart, d.sessionItems, d.sessionBytes = now, 0, 0
	}
	d.lastUpload, d.lastRequest, d.current = now, now, name
	d.sessionItems++
	d.sessionBytes += size
}

// deviceStatus is one phone's live status as the settings page shows it.
type deviceStatus struct {
	State        string `json:"state"` // "uploading", "connected" or "away"
	Current      string `json:"current,omitempty"`
	Receiving    int64  `json:"receiving_bytes,omitempty"` // of the files arriving now
	SessionItems int    `json:"session_items,omitempty"`
	SessionBytes int64  `json:"session_bytes,omitempty"`
	SessionStart int64  `json:"session_start,omitempty"`
	LibraryDone  int    `json:"library_done,omitempty"`
	LibraryTotal int    `json:"library_total,omitempty"`
	LibraryAt    int64  `json:"library_at,omitempty"`
	// On the phone, by kind (from app versions that send it).
	Phone *phoneMedia `json:"phone,omitempty"`
}

func (a *activityLog) status(device string, now time.Time) deviceStatus {
	a.mu.Lock()
	defer a.mu.Unlock()
	d := a.m[device]
	if d == nil {
		return deviceStatus{State: "away"}
	}
	st := deviceStatus{State: "away"}
	switch {
	case d.receiving > 0 || now.Sub(d.lastUpload) < 30*time.Second:
		st.State, st.Current, st.Receiving = "uploading", d.current, d.inFlight
	case now.Sub(d.lastRequest) < 90*time.Second:
		st.State = "connected"
	}
	if now.Sub(d.lastUpload) < sessionGap*6 && d.sessionItems > 0 {
		st.SessionItems, st.SessionBytes, st.SessionStart = d.sessionItems, d.sessionBytes, d.sessionStart.Unix()
	}
	if d.libTotal > 0 {
		st.LibraryDone, st.LibraryTotal, st.LibraryAt = d.libDone, d.libTotal, d.libAt.Unix()
	}
	if d.libMedia != nil {
		m := *d.libMedia
		st.Phone = &m
	}
	return st
}
