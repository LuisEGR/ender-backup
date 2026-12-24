package main

import (
	"path/filepath"
	"strings"
)

// What the computer holds of each phone's library, whoever sent it: a phone's items match
// files by ID or by content (another phone, an earlier install of the app, files already
// in the folder), so the settings page counts the items themselves, not just what this
// phone uploaded. Each status check records which files hold the items it asked about.

const phoneItemsSchema = `
CREATE TABLE IF NOT EXISTS phone_items (
	device_id TEXT NOT NULL,
	asset_id  TEXT NOT NULL,
	rel_path  TEXT NOT NULL,
	video     INTEGER NOT NULL DEFAULT 0, -- a video (no photo among its files)
	bytes     INTEGER NOT NULL DEFAULT 0, -- its size on the phone
	PRIMARY KEY (device_id, asset_id, rel_path)
);`

// phoneItem is one item a phone asked about: the files holding it (none if it isn't
// backed up).
type phoneItem struct {
	assetID string
	paths   []string
	video   bool
	bytes   int64
}

// newPhoneItem describes a checked asset from what the phone sent.
func newPhoneItem(a checkAsset, paths []string) phoneItem {
	it := phoneItem{assetID: a.ID, paths: paths, video: true}
	names := []string{}
	for _, r := range a.Resources {
		it.bytes += r.Size
		names = append(names, r.Name)
	}
	if len(names) == 0 {
		names = paths
	}
	for _, n := range names {
		if photoExts[strings.ToLower(filepath.Ext(n))] {
			it.video = false
		}
	}
	return it
}

// RecordPhoneItems remembers which files hold these items of a phone.
func (s *Store) RecordPhoneItems(deviceID string, items []phoneItem) error {
	if len(items) == 0 {
		return nil
	}
	tx, err := s.db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()
	for _, it := range items {
		if _, err := tx.Exec(`DELETE FROM phone_items WHERE device_id = ? AND asset_id = ?`, deviceID, it.assetID); err != nil {
			return err
		}
		for _, p := range it.paths {
			if _, err := tx.Exec(`INSERT OR IGNORE INTO phone_items (device_id, asset_id, rel_path, video, bytes) VALUES (?, ?, ?, ?, ?)`,
				deviceID, it.assetID, p, it.video, it.bytes); err != nil {
				return err
			}
		}
	}
	return tx.Commit()
}

// Holdings is what the computer holds of one phone's library: photos (live photos
// included) and videos, their size, and how many have a compressed copy and its size.
type Holdings struct {
	Photos, Videos                             int64
	PhotoBytes, VideoBytes                     int64
	CompressedPhotos, CompressedVideos         int64
	CompressedPhotoBytes, CompressedVideoBytes int64
}

// Holdings counts the phone's items found on its checks, plus what it uploaded itself
// that no check has covered yet.
func (s *Store) Holdings(deviceID string) (Holdings, error) {
	var h Holdings
	rows, err := s.db.Query(`
		WITH own AS (
			SELECT a.asset_id, a.media_type = 'video' AS video,
				(SELECT COALESCE(SUM(f.size), 0) FROM files f WHERE f.device_id = a.device_id AND f.asset_id = a.asset_id) AS bytes
			FROM assets a WHERE a.device_id = ?1 AND a.completed_at IS NOT NULL AND a.deleted_from_device_at IS NULL
				AND NOT EXISTS (SELECT 1 FROM phone_items p WHERE p.device_id = ?1 AND p.asset_id = a.asset_id)),
		seen AS (SELECT asset_id, MAX(video) AS video, MAX(bytes) AS bytes FROM phone_items WHERE device_id = ?1 GROUP BY asset_id),
		items AS (SELECT * FROM own UNION ALL SELECT * FROM seen),
		paths AS (
			SELECT asset_id, rel_path FROM phone_items WHERE device_id = ?1
			UNION SELECT f.asset_id, f.rel_path FROM files f JOIN own o ON o.asset_id = f.asset_id WHERE f.device_id = ?1),
		comp AS (
			SELECT p.asset_id, SUM(c.out_size) AS out FROM paths p
			JOIN conversions c ON c.src_rel = p.rel_path AND c.out_rel <> '' GROUP BY p.asset_id)
		SELECT i.video, COUNT(*), COALESCE(SUM(i.bytes), 0), COUNT(c.asset_id), COALESCE(SUM(c.out), 0)
		FROM items i LEFT JOIN comp c ON c.asset_id = i.asset_id GROUP BY i.video`, deviceID)
	if err != nil {
		return h, err
	}
	defer rows.Close()
	for rows.Next() {
		var video bool
		var n, bytes, comp, compBytes int64
		if err := rows.Scan(&video, &n, &bytes, &comp, &compBytes); err != nil {
			return h, err
		}
		if video {
			h.Videos, h.VideoBytes, h.CompressedVideos, h.CompressedVideoBytes = n, bytes, comp, compBytes
		} else {
			h.Photos, h.PhotoBytes, h.CompressedPhotos, h.CompressedPhotoBytes = n, bytes, comp, compBytes
		}
	}
	return h, rows.Err()
}
