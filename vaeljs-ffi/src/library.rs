//! Bounded dynamic library registry.

use std::collections::HashMap;
use std::ffi::{OsStr, c_void};
use std::path::Path;

use libloading::Library;

use crate::error::{FfiError, Result};

/// Maximum simultaneously open libraries (including the current process
/// namespace).
pub const MAX_OPEN_LIBRARIES: usize = 64;

/// Maximum accepted shared-library path length in bytes.
pub const MAX_LIBRARY_PATH_BYTES: usize = 4096;

/// Maximum accepted symbol name length in bytes.
pub const MAX_SYMBOL_NAME_BYTES: usize = 4096;

/// A loaded shared library and, for Linux fd-pinned loads, the owned
/// descriptor that pins `/proc/self/fd/<fd>` to the authorized file.
///
/// Field declaration order is load-bearing: fields drop in declaration
/// order, so `library` (`dlclose`) drops BEFORE `pin` (fd close). The
/// descriptor therefore stays reserved for the entire lifetime of the
/// loaded library — its fd number can never be reused by a subsequent
/// `open()` while the library is still loaded, which would otherwise
/// let a later `dlopen("/proc/self/fd/<same-number>")` name the wrong
/// file.
pub struct LoadedLibrary {
    library: Library,
    // Never read: held purely so the fd stays reserved until after
    // `library` drops (field order). The `_` prefix marks that intent.
    _pin: Option<std::fs::File>,
}

impl LoadedLibrary {
    fn new(library: Library, pin: Option<std::fs::File>) -> Self {
        Self { library, _pin: pin }
    }

    /// The underlying loader handle.
    #[must_use]
    pub fn library(&self) -> &Library {
        &self.library
    }
}

/// Opaque handle allocator and library table.
pub struct LibraryRegistry {
    next: u64,
    libraries: HashMap<u64, LoadedLibrary>,
    /// Libraries closed while a call was still on the stack. They stay loaded
    /// (but unreachable by handle) until the outermost call returns, so
    /// `dlclose` never unloads code that is currently executing.
    retired: Vec<LoadedLibrary>,
}

impl std::fmt::Debug for LibraryRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LibraryRegistry")
            .field("open", &self.libraries.len())
            .finish()
    }
}

impl Default for LibraryRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl LibraryRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            next: 1,
            libraries: HashMap::new(),
            retired: Vec::new(),
        }
    }

    /// Returns the number of open libraries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.libraries.len()
    }

    /// Returns whether no libraries are open.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.libraries.is_empty()
    }

    /// Loads a shared library, or the current process symbol namespace when
    /// `path` is `None` (`RTLD_DEFAULT` on POSIX,
    /// `GetModuleHandleExW(0, NULL, ...)` on Windows).
    ///
    /// `dlopen` runs library constructors, which may call back into JS
    /// (through a retained closure) and re-enter the FFI runtime. Callers
    /// that hold a `RefCell` borrow across this call would panic inside
    /// foreign frames, so the runtime loads through this free function
    /// *outside* every borrow and only inserts the result afterwards
    /// (NFFI-01).
    ///
    /// # Errors
    ///
    /// Returns [`FfiError::InvalidArgType`] for an over-long path or
    /// [`FfiError::CallFailed`] when the OS loader refuses the image.
    pub fn load(path: Option<&str>) -> Result<LoadedLibrary> {
        if let Some(path) = path
            && path.len() > MAX_LIBRARY_PATH_BYTES
        {
            return Err(FfiError::InvalidArgType(format!(
                "Library path exceeds {MAX_LIBRARY_PATH_BYTES} bytes"
            )));
        }
        match path {
            None => current_process_library().map(|library| LoadedLibrary::new(library, None)),
            Some(path) => {
                let os_path = OsStr::new(path);
                // SAFETY: loading a shared library runs arbitrary native
                // initialization code. `node:ffi` is an explicitly unsafe,
                // trusted-local capability; the facade's access policy gates
                // untrusted origins before this call.
                unsafe { Library::new(os_path) }
                    .map(|library| LoadedLibrary::new(library, None))
                    .map_err(|error| {
                        FfiError::CallFailed(format!("dlopen failed: {path}: {error}"))
                    })
            }
        }
    }

    /// Loads a bare soname (no path separator) through the OS loader
    /// search path, exactly as `dlopen(soname)` would.
    ///
    /// # Errors
    ///
    /// Returns [`FfiError::InvalidArgType`] for an over-long soname or
    /// [`FfiError::CallFailed`] when the OS loader refuses the image.
    pub fn load_soname(soname: &str) -> Result<LoadedLibrary> {
        if soname.len() > MAX_LIBRARY_PATH_BYTES {
            return Err(FfiError::InvalidArgType(format!(
                "Library path exceeds {MAX_LIBRARY_PATH_BYTES} bytes"
            )));
        }
        // SAFETY: loading a shared library runs arbitrary native
        // initialization code. `node:ffi` is an explicitly unsafe,
        // trusted-local capability; the facade's access policy gates
        // untrusted origins before this call (the permission
        // authorizer has already authorized this exact soname).
        unsafe { Library::new(OsStr::new(soname)) }
            .map(|library| LoadedLibrary::new(library, None))
            .map_err(|error| FfiError::CallFailed(format!("dlopen failed: {soname}: {error}")))
    }

    /// Loads the library at an already-canonicalized `canonical` path.
    ///
    /// On Linux the file is opened once with
    /// `O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK`, verified to be
    /// a regular file, and the descriptor is bound back to `canonical`
    /// through `/proc/self/fd/<fd>`; the loader loads that descriptor
    /// and the owned descriptor is retained inside the returned
    /// [`LoadedLibrary`] for its whole lifetime — so a
    /// parent-directory symlink swap or rename between the caller's
    /// canonicalize+authorize step and `dlopen` cannot substitute a
    /// different file than the one that was checked, and the fd number
    /// cannot be reused by a later `open()` while this library is
    /// loaded. Other platforms load the canonical path directly.
    ///
    /// # Errors
    ///
    /// Returns [`FfiError::InvalidArgType`] for an over-long path or
    /// [`FfiError::CallFailed`] when the OS loader refuses the image.
    pub fn load_canonical_path(canonical: &Path) -> Result<LoadedLibrary> {
        if canonical.as_os_str().len() > MAX_LIBRARY_PATH_BYTES {
            return Err(FfiError::InvalidArgType(format!(
                "Library path exceeds {MAX_LIBRARY_PATH_BYTES} bytes"
            )));
        }
        #[cfg(target_os = "linux")]
        {
            load_linux_pinned(canonical)
        }
        #[cfg(not(target_os = "linux"))]
        {
            // SAFETY: loading a shared library runs arbitrary native
            // initialization code. `node:ffi` is an explicitly unsafe,
            // trusted-local capability; the facade's access policy gates
            // untrusted origins before this call (the permission
            // authorizer has already authorized this exact canonical
            // path).
            unsafe { Library::new(canonical.as_os_str()) }
                .map(|library| LoadedLibrary::new(library, None))
                .map_err(|error| {
                    FfiError::CallFailed(format!("dlopen failed: {}: {error}", canonical.display()))
                })
        }
    }

    /// Inserts a previously loaded library and returns its opaque handle.
    ///
    /// On [`FfiError::TooManyLibraries`] the library is returned to the
    /// caller uninserted, so it can be dropped (`dlclose`) outside every
    /// borrow instead of inside this `&mut self` method.
    pub fn insert_new(
        &mut self,
        library: LoadedLibrary,
    ) -> std::result::Result<u64, (FfiError, LoadedLibrary)> {
        if self.libraries.len() >= MAX_OPEN_LIBRARIES {
            return Err((FfiError::TooManyLibraries, library));
        }
        let handle = self.next;
        self.next = self.next.wrapping_add(1).max(1);
        self.libraries.insert(handle, library);
        Ok(handle)
    }

    /// Opens a shared library, or the current process symbol namespace when
    /// `path` is `None` (`RTLD_DEFAULT` on POSIX,
    /// `GetModuleHandleExW(0, NULL, ...)` on Windows).
    ///
    /// # Errors
    ///
    /// Returns [`FfiError::InvalidArgType`] for an over-long path,
    /// [`FfiError::TooManyLibraries`] at the bound, or
    /// [`FfiError::CallFailed`] when the OS loader refuses the image.
    pub fn open(&mut self, path: Option<&str>) -> Result<u64> {
        if self.libraries.len() >= MAX_OPEN_LIBRARIES {
            return Err(FfiError::TooManyLibraries);
        }
        let library = Self::load(path)?;
        self.insert_new(library).map_err(|(error, _dropped)| error)
    }

    /// Removes a library from the handle table and returns it without
    /// unloading it, so the caller can drop (`dlclose`) it outside every
    /// borrow — `dlclose` runs `DT_FINI` code that may re-enter JS
    /// (NFFI-01/NFFI-02).
    ///
    /// # Errors
    ///
    /// Returns [`FfiError::LibraryClosed`] for an unknown or
    /// already-closed handle.
    pub fn take(&mut self, handle: u64) -> Result<LoadedLibrary> {
        self.libraries
            .remove(&handle)
            .ok_or(FfiError::LibraryClosed)
    }

    /// Parks a taken library for deferred unloading, or drops it through
    /// the returned handle when `deferred` is false.
    ///
    /// Returns the library to unload immediately when `deferred` is
    /// false; the caller must drop it outside any registry borrow.
    pub fn retire_or_return(
        &mut self,
        library: LoadedLibrary,
        deferred: bool,
    ) -> Option<LoadedLibrary> {
        if deferred {
            self.retired.push(library);
            None
        } else {
            Some(library)
        }
    }

    /// Takes every deferred library out of the registry so the caller can
    /// drop them (`dlclose`) outside any borrow.
    pub fn take_retired(&mut self) -> Vec<LoadedLibrary> {
        std::mem::take(&mut self.retired)
    }

    /// Closes a library by handle.
    ///
    /// When `deferred` is true the library is removed from the handle table
    /// immediately (so descendants and callbacks see it as closed) but its
    /// `dlclose` is postponed until [`Self::flush_retired`] runs, which the
    /// runtime calls after the outermost native call returns. Closing a library
    /// from inside one of its own callbacks must never unload the code that is
    /// still executing.
    ///
    /// # Errors
    ///
    /// Returns [`FfiError::LibraryClosed`] for an unknown or already-closed
    /// handle.
    pub fn close(&mut self, handle: u64, deferred: bool) -> Result<()> {
        let library = self
            .libraries
            .remove(&handle)
            .ok_or(FfiError::LibraryClosed)?;
        if deferred {
            self.retired.push(library);
        }
        Ok(())
    }

    /// Drops the handles freed by deferred closes. Safe to call at any time;
    /// dropping a `Library` triggers `dlclose`.
    pub fn flush_retired(&mut self) {
        self.retired.clear();
    }

    /// Resolves a symbol to a native address.
    ///
    /// # Errors
    ///
    /// Returns [`FfiError::LibraryClosed`] for a closed handle,
    /// [`FfiError::InvalidArgType`] for an over-long or NUL-containing name,
    /// or [`FfiError::CallFailed`] when `dlsym` finds no symbol.
    pub fn symbol(&self, handle: u64, name: &str) -> Result<u64> {
        if name.len() > MAX_SYMBOL_NAME_BYTES {
            return Err(FfiError::InvalidArgType(format!(
                "Symbol name exceeds {MAX_SYMBOL_NAME_BYTES} bytes"
            )));
        }
        if name.as_bytes().contains(&0) {
            return Err(FfiError::InvalidArgType(
                "Symbol name must not contain null bytes".to_owned(),
            ));
        }
        let loaded = self.libraries.get(&handle).ok_or(FfiError::LibraryClosed)?;
        // SAFETY: the symbol is only converted to an address here; calling it
        // is the explicit unsafe operation the user requested.
        let symbol = unsafe { loaded.library().get::<*mut c_void>(name.as_bytes()) }
            .map_err(|error| FfiError::CallFailed(format!("dlsym failed: {name}: {error}")))?;
        // SAFETY: the address is copied immediately while the registry keeps
        // the owning library alive.
        let pointer =
            unsafe { symbol.try_as_raw_ptr() }.map_or(0, |pointer| pointer as usize as u64);
        if pointer == 0 {
            return Err(FfiError::CallFailed(format!(
                "dlsym failed: {name}: symbol resolved to a null address"
            )));
        }
        Ok(pointer)
    }
}

/// Linux fd-pinned load: open `canonical` with
/// `O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK`, verify it is a
/// regular file and still names `canonical` through `/proc/self/fd`,
/// and `dlopen` the descriptor path. The owned descriptor is moved
/// into the returned [`LoadedLibrary`] and stays alive for the whole
/// lifetime of the loaded library (dropping only after the loader
/// handle), so its fd number can never be reused by a subsequent
/// `open()` — and thus re-named by a later
/// `dlopen("/proc/self/fd/<fd>")` — while this library is loaded.
#[cfg(target_os = "linux")]
fn load_linux_pinned(canonical: &Path) -> Result<LoadedLibrary> {
    use std::os::fd::AsRawFd as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC | libc::O_NONBLOCK)
        .open(canonical)
        .map_err(|error| {
            FfiError::CallFailed(format!("dlopen failed: {}: {error}", canonical.display()))
        })?;
    let metadata = file.metadata().map_err(|error| {
        FfiError::CallFailed(format!("dlopen failed: {}: {error}", canonical.display()))
    })?;
    if !metadata.is_file() {
        return Err(FfiError::CallFailed(format!(
            "dlopen failed: {}: not a regular file",
            canonical.display()
        )));
    }
    let fd_path = format!("/proc/self/fd/{}", file.as_raw_fd());
    // Bind the descriptor to the path that was checked: a parent
    // directory swapped after `canonicalize` shows up here as a
    // different dentry than `canonical`.
    let walked = std::fs::read_link(&fd_path).map_err(|error| {
        FfiError::CallFailed(format!("dlopen failed: {}: {error}", canonical.display()))
    })?;
    if walked != canonical {
        return Err(FfiError::CallFailed(format!(
            "dlopen failed: {}: library path changed during open",
            canonical.display()
        )));
    }
    // SAFETY: loading a shared library runs arbitrary native
    // initialization code. `node:ffi` is an explicitly unsafe,
    // trusted-local capability; the facade's access policy gates
    // untrusted origins before this call (the permission authorizer
    // has already authorized this exact canonical path, and the fd
    // above pins that exact file for the load).
    let library = unsafe { Library::new(OsStr::new(&fd_path)) }.map_err(|error| {
        FfiError::CallFailed(format!("dlopen failed: {}: {error}", canonical.display()))
    })?;
    // Keep the owned fd alive inside the entry: it drops only after
    // `library` (`dlclose`) when the entry itself is dropped, so the
    // fd number stays reserved while the library is loaded.
    Ok(LoadedLibrary::new(library, Some(file)))
}

#[cfg(unix)]
fn current_process_library() -> Result<Library> {
    Ok(libloading::os::unix::Library::this().into())
}

#[cfg(windows)]
fn current_process_library() -> Result<Library> {
    libloading::os::windows::Library::this()
        .map(Into::into)
        .map_err(|error| FfiError::CallFailed(format!("GetModuleHandleExW failed: {error}")))
}

#[cfg(not(any(unix, windows)))]
fn current_process_library() -> Result<Library> {
    Err(FfiError::CallFailed(
        "The current process symbol namespace is unsupported on this platform".to_owned(),
    ))
}
