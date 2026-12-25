//! Reads the code in a picture from a camera.

/// What the code says in a picture that is grey and `width` wide. Gives nothing when there is none.
pub fn read(grey: &[u8], width: usize) -> Option<String> {
    let height = grey.len().checked_div(width)?;
    let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| grey.get(y * width + x).copied().unwrap_or(0));
    picture.detect_grids().into_iter().find_map(|grid| grid.decode().ok()).map(|(_, words)| words)
}
