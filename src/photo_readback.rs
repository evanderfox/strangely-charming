// Divert only our world-icon request. Normal F2, CLI and world icons retain their own writer.
fn take_gazetteer_photo(
    pending: &mut sunrise_client::gfx::PendingScreenshot,
) -> std::ops::ControlFlow<Option<std::result::Result<[u32; 2], String>>> {
    let Some(nonce) = strangely_charming::journal_photo::marker_nonce(&pending.path) else {
        return std::ops::ControlFlow::Continue(());
    };
    let frame = pending.image_mut();
    let image =
        mod_api::ScreenshotImage::new(frame.width, frame.height, std::mem::take(&mut frame.rgba));
    strangely_charming::journal_photo::captured(nonce, image);
    std::ops::ControlFlow::Break(None)
}
