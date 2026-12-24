package main

import (
	"fmt"
	"os"
	"runtime"
	"syscall"
	"unsafe"

	"golang.org/x/sys/windows"
)

// Favorites are Explorer shortcuts (.lnk), made with the shell's own IShellLink so they
// show the picture's thumbnail. They also store the target relative to the shortcut,
// so they keep working when the drive gets another letter.

const (
	favoriteLinks   = true
	favoriteLinkExt = ".lnk"
)

var (
	procCoCreateInstance = windows.NewLazySystemDLL("ole32.dll").NewProc("CoCreateInstance")

	clsidShellLink = windows.GUID{Data1: 0x00021401, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iidShellLinkW  = windows.GUID{Data1: 0x000214F9, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
	iidPersistFile = windows.GUID{Data1: 0x0000010B, Data4: [8]byte{0xC0, 0, 0, 0, 0, 0, 0, 0x46}}
)

// Vtable slots used.
const (
	comQueryInterface = 0
	comRelease        = 2
	linkGetPath       = 3
	linkSetRelative   = 18
	linkSetPath       = 20
	persistLoad       = 5
	persistSave       = 6
)

// comMethod returns the address of a COM object's method.
func comMethod(obj unsafe.Pointer, slot int) uintptr {
	vtbl := *(*unsafe.Pointer)(obj)
	return *(*uintptr)(unsafe.Add(vtbl, slot*int(unsafe.Sizeof(uintptr(0)))))
}

func hresult(what string, r uintptr) error {
	if int32(r) < 0 {
		return fmt.Errorf("%s: 0x%08X", what, uint32(r))
	}
	return nil
}

// withShellLink runs f with a fresh IShellLink and its IPersistFile, on a thread with COM.
func withShellLink(f func(link, file unsafe.Pointer) error) error {
	var sl unsafe.Pointer
	r, _, _ := procCoCreateInstance.Call(uintptr(unsafe.Pointer(&clsidShellLink)), 0, windows.CLSCTX_INPROC_SERVER,
		uintptr(unsafe.Pointer(&iidShellLinkW)), uintptr(unsafe.Pointer(&sl)))
	if err := hresult("CoCreateInstance", r); err != nil {
		return err
	}
	defer syscall.SyscallN(comMethod(sl, comRelease), uintptr(sl))
	var pf unsafe.Pointer
	r, _, _ = syscall.SyscallN(comMethod(sl, comQueryInterface), uintptr(sl), uintptr(unsafe.Pointer(&iidPersistFile)), uintptr(unsafe.Pointer(&pf)))
	if err := hresult("IPersistFile", r); err != nil {
		return err
	}
	defer syscall.SyscallN(comMethod(pf, comRelease), uintptr(pf))
	return f(sl, pf)
}

func withCOM(f func()) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	if err := windows.CoInitializeEx(0, windows.COINIT_APARTMENTTHREADED); err == nil {
		defer windows.CoUninitialize()
	}
	f()
}

// makeFavoriteLinks writes each shortcut (replacing one already there), dated like its
// target so the folder sorts by date. It returns one error per job.
func makeFavoriteLinks(jobs []linkJob) []error {
	errs := make([]error, len(jobs))
	if len(jobs) == 0 {
		return errs
	}
	withCOM(func() {
		for i, j := range jobs {
			errs[i] = withShellLink(func(sl, pf unsafe.Pointer) error {
				target, err := windows.UTF16PtrFromString(j.target)
				if err != nil {
					return err
				}
				link, err := windows.UTF16PtrFromString(j.link)
				if err != nil {
					return err
				}
				r, _, _ := syscall.SyscallN(comMethod(sl, linkSetPath), uintptr(sl), uintptr(unsafe.Pointer(target)))
				if err := hresult("SetPath", r); err != nil {
					return err
				}
				r, _, _ = syscall.SyscallN(comMethod(sl, linkSetRelative), uintptr(sl), uintptr(unsafe.Pointer(link)), 0)
				if err := hresult("SetRelativePath", r); err != nil {
					return err
				}
				r, _, _ = syscall.SyscallN(comMethod(pf, persistSave), uintptr(pf), uintptr(unsafe.Pointer(link)), 1)
				return hresult("Save", r)
			})
			if errs[i] == nil {
				if st, err := os.Stat(j.target); err == nil {
					os.Chtimes(j.link, st.ModTime(), st.ModTime())
				}
			}
		}
	})
	return errs
}

// favoriteLinkTarget reads where a shortcut points.
func favoriteLinkTarget(link string) (string, error) {
	var out string
	var err error
	withCOM(func() {
		err = withShellLink(func(sl, pf unsafe.Pointer) error {
			p, err := windows.UTF16PtrFromString(link)
			if err != nil {
				return err
			}
			r, _, _ := syscall.SyscallN(comMethod(pf, persistLoad), uintptr(pf), uintptr(unsafe.Pointer(p)), 0)
			if err := hresult("Load", r); err != nil {
				return err
			}
			buf := make([]uint16, windows.MAX_LONG_PATH)
			r, _, _ = syscall.SyscallN(comMethod(sl, linkGetPath), uintptr(sl), uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf)), 0, 0)
			if err := hresult("GetPath", r); err != nil {
				return err
			}
			out = windows.UTF16ToString(buf)
			return nil
		})
	})
	return out, err
}
