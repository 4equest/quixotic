use windows::Win32::Graphics::DirectWrite::*;
fn main() -> windows::core::Result<()> {
    unsafe {
        let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut list = None;
        write.GetSystemFontCollection(&mut list, true)?;
        let list = list.unwrap();
        for i in 0..list.GetFontFamilyCount() {
            let family = list.GetFontFamily(i)?;
            let names = family.GetFamilyNames()?;
            let mut buffer = vec![0u16; names.GetStringLength(0)? as usize + 1];
            names.GetString(0, &mut buffer)?;
            let name = String::from_utf16_lossy(&buffer);
            if name.contains("Hiragino")
                || name.contains("ヒラギノ")
                || name.contains("Koburina")
                || name.starts_with("Inter\0")
            {
                let weights = (0..family.GetFontCount())
                    .map(|j| family.GetFont(j).unwrap().GetWeight().0)
                    .collect::<Vec<_>>();
                println!("{} {:?}", name.trim_end_matches('\0'), weights);
            }
        }
    }
    Ok(())
}
