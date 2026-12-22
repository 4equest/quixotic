//! shell32.dll has its own numbers for the same three folder icons. Reuse the
//! artwork in QuixoticFolders.dll for them in a second resource-only DLL.
use super::{
    BTreeMap, BTreeSet, Command, DestroyIcon, EnumResourceNamesW, GROUP, H, IMAGE, Module, Name,
    check_icon, entries, fs, null_mut, num, raw, record, size, w, wide,
};

const DLL: &str = "QuixoticShellFolders.dll";
const TEMP: &str = r"tmp\QuixoticShellFolders.dll";
// (shell32 group, corresponding imageres group, first shell32 RT_ICON)
const GROUPS: [(u16, u16, u16); 3] = [(4, 3, 94), (5, 4, 102), (16772, 162, 1615)];
const SIZES: [usize; 8] = [16, 20, 24, 32, 40, 48, 64, 256];

#[link(name = "user32")]
unsafe extern "system" {
    fn PrivateExtractIconsW(
        file: Name,
        index: i32,
        x: i32,
        y: i32,
        icons: *mut H,
        ids: *mut u32,
        count: u32,
        flags: u32,
    ) -> u32;
}

fn exact(file: &[u16], group: u16, size: i32) {
    const LR_EXACTSIZEONLY: u32 = 0x10000;
    let mut icon = null_mut();
    let count = unsafe {
        PrivateExtractIconsW(
            file.as_ptr(),
            -i32::from(group),
            size,
            size,
            &mut icon,
            null_mut(),
            1,
            LR_EXACTSIZEONLY,
        )
    };
    if !icon.is_null() {
        unsafe { DestroyIcon(icon) };
    }
    assert!(
        count == 1 && !icon.is_null(),
        "Extraction failed for #{group} at {size}px"
    );
}

fn dword(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

// Refuse non-numeric groups as well: if they were ignored, a shared frame
// could silently change the appearance of an unrelated Windows icon.
fn numeric_ids(lib: &Module, kind: u16) -> BTreeSet<u16> {
    extern "system" fn count(_: H, _: Name, _: Name, out: isize) -> i32 {
        unsafe { *(out as *mut usize) += 1 };
        1
    }
    let mut total = 0usize;
    assert_ne!(
        unsafe { EnumResourceNamesW(lib.0, num(kind), count, (&raw mut total) as isize) },
        0
    );
    let ids = lib.ids(kind);
    assert_eq!(ids.len(), total, "Unexpected named resource of type {kind}");
    ids
}

fn survey(shell: &Module, original: &Module) {
    let mut owners = BTreeMap::<u16, Vec<u16>>::new();
    let all = numeric_ids(shell, GROUP);
    for &g in &all {
        // Fail closed on a multi-language input until every variant is checked.
        shell.lang(GROUP, g);
        for e in entries(shell.read(GROUP, g)) {
            owners.entry(w(e, 12)).or_default().push(g);
        }
    }
    println!(
        "Checked all {} shell32 groups for shared RT_ICON IDs",
        all.len()
    );
    for (g, source, first) in GROUPS {
        let base = shell.read(GROUP, g);
        let reference = original.read(GROUP, source);
        let lang = shell.lang(GROUP, g);
        let mut ids = BTreeSet::new();
        let mut sizes = BTreeSet::new();
        assert_eq!(entries(base).count(), 8);
        assert_eq!(entries(reference).count(), 8);
        print!("shell32 #{g} = imageres #{source}, lang {lang}  ");
        for (e, other) in entries(base).zip(entries(reference)) {
            let n = size(e);
            let id = w(e, 12);
            assert!(sizes.insert(n) && ids.insert(id));
            assert_eq!(&e[..12], &other[..12]);
            assert_eq!(owners[&id], [g], "shared RT_ICON {id}");
            assert_eq!(shell.lang(IMAGE, id), lang);
            let current = shell.read(IMAGE, id);
            assert_eq!(current.len(), dword(e, 8) as usize);
            assert!(
                current == original.read(IMAGE, w(other, 12)),
                "Windows artwork mismatch at group {g}, size {n}"
            );
            print!("{n}px={id} ");
        }
        assert_eq!(sizes, SIZES.into_iter().collect());
        assert_eq!(ids, (first..first + 8).collect());
        println!();
    }
}

struct Resource {
    kind: u16,
    id: u16,
    lang: u16,
    data: Vec<u8>,
}

fn resources(shell: &Module, theme: &Module) -> Vec<Resource> {
    let mut resources = Vec::new();
    for (g, source, _) in GROUPS {
        let mut group = shell.read(GROUP, g).to_vec();
        let art = theme.read(GROUP, source);
        assert_eq!(entries(art).count(), 8);
        for (e, a) in group[6..].chunks_exact_mut(14).zip(entries(art)) {
            let id = w(e, 12);
            let n = size(e);
            assert_eq!(&e[..8], &a[..8]);
            let data = theme.read(IMAGE, w(a, 12));
            assert_eq!(data.len(), dword(a, 8) as usize);
            let before = shell.read(IMAGE, id);
            let old = raw(n, before);
            let new = raw(n, data);
            assert!(old != new);
            assert!(
                old.chunks_exact(4)
                    .zip(new.chunks_exact(4))
                    .all(|(x, y)| x[3] == y[3])
            );
            if before.starts_with(&[137, 80]) {
                assert!(data.starts_with(&[137, 80]));
            } else {
                assert_eq!(&before[..40], &data[..40]);
                assert_eq!(&before[40 + 4 * n * n..], &data[40 + 4 * n * n..]);
            }
            // Only the byte count changes. Both names (group and frame) and
            // both language IDs come from shell32, never from imageres.
            e[8..12].copy_from_slice(&a[8..12]);
            resources.push(Resource {
                kind: IMAGE,
                id,
                lang: shell.lang(IMAGE, id),
                data: data.to_vec(),
            });
        }
        resources.push(Resource {
            kind: GROUP,
            id: g,
            lang: shell.lang(GROUP, g),
            data: group,
        });
    }
    resources
}

fn check(path: &str, expected: &[Resource]) {
    let file = wide(
        std::env::current_dir()
            .unwrap()
            .join(path)
            .to_str()
            .unwrap(),
    );
    let data = fs::read(path).unwrap();
    assert_eq!(&data[..2], b"MZ");
    let pe = dword(&data, 0x3c) as usize;
    assert_eq!(&data[pe..pe + 4], b"PE\0\0");
    assert_eq!(w(&data, pe + 4), 0x8664);
    assert_ne!(w(&data, pe + 22) & 0x2000, 0); // IMAGE_FILE_DLL
    let opt = pe + 24;
    assert_eq!(w(&data, opt), 0x20b);
    assert_eq!(dword(&data, opt + 4), 0); // SizeOfCode
    assert_eq!(dword(&data, opt + 16), 0); // AddressOfEntryPoint
    assert_eq!(&data[opt + 112..opt + 128], &[0; 16]); // no imports or exports
    assert_ne!(dword(&data, opt + 128), 0);
    let table = opt + w(&data, pe + 20) as usize;
    for i in 0..w(&data, pe + 6) as usize {
        assert_eq!(dword(&data, table + 40 * i + 36) & 0x20000020, 0);
    }
    let lib = Module::load(path);
    for kind in [IMAGE, GROUP] {
        let ids = numeric_ids(&lib, kind);
        let want = expected
            .iter()
            .filter(|r| r.kind == kind)
            .map(|r| r.id)
            .collect();
        assert_eq!(ids, want);
        assert_eq!(ids.len(), if kind == IMAGE { 24 } else { 3 });
    }
    let mut pixels = 0;
    for r in expected {
        assert_eq!(lib.lang(r.kind, r.id), r.lang);
        let bytes = lib.read(r.kind, r.id);
        assert!(bytes == r.data, "Mismatched resource {}/{}", r.kind, r.id);
        if r.kind == GROUP {
            for e in entries(bytes) {
                let n = size(e);
                check_icon(lib.0, r.id, n);
                exact(&file, r.id, n as i32);
                pixels += n * n;
            }
        }
    }
    println!(
        "Verified {path}: resources only, 3 groups, 24 frames, {pixels} pixels, 24 LoadImageW and 24 exact PrivateExtractIconsW calls."
    );
}

pub(super) fn run(original: &Module, action: &str) {
    let path = format!(
        r"{}\SystemResources\shell32.dll.mun",
        std::env::var("SystemRoot").unwrap()
    );
    let shell = Module::load(&path);
    survey(&shell, original);
    if action == "Survey" {
        return;
    }
    let theme = Module::load(r".\QuixoticFolders.dll");
    let expected = resources(&shell, &theme);
    if action == "Build" {
        let mut res = Vec::new();
        record(&mut res, 0, 0, 0, &[]);
        for r in &expected {
            record(&mut res, r.kind, r.id, r.lang, &r.data);
        }
        fs::write(r"tmp\shell-art.res", res).unwrap();
        let ok = Command::new("link.exe")
            .args([
                "/nologo",
                "/DLL",
                "/NOENTRY",
                "/NODEFAULTLIB",
                "/Brepro",
                "/MACHINE:X64",
                &format!("/OUT:{TEMP}"),
                r"tmp\shell-art.res",
            ])
            .status()
            .unwrap();
        assert!(ok.success());
        check(TEMP, &expected);
        if fs::read(DLL).ok().as_ref() != Some(&fs::read(TEMP).unwrap()) {
            fs::rename(TEMP, DLL).unwrap();
        }
    } else {
        assert_eq!(action, "Check");
    }
    check(r".\QuixoticShellFolders.dll", &expected);
}
