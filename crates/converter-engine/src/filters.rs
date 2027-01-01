//! What is done to the image between its two codecs: its size and its colours.

use crate::decide::NewImage;
use crate::describe::Image;

/// What is white on paper in HDR, in candelas per square metre (ITU-R BT.2408): it becomes the
/// white of an ordinary screen.
const WHITE: &str = "203";

/// The filters of `ffmpeg` that make one image of the other. None if nothing has to be done.
/// `ffmpeg` has already turned the image.
pub(crate) fn of(image: &Image, new: &NewImage) -> Option<String> {
    if new.goal.is_none() {
        // DNxHR always announces BT.709 for what is not HDR: without this, a red would become
        // orange.
        return is_old(image).then(|| "scale=out_color_matrix=bt709".to_owned());
    }
    let (width, height) = (new.width, new.height);
    let mut filters = Vec::new();
    // The decoder of DNxHR says BT.709 even for HDR: only the container is right.
    let told = [
        ("colorspace", &image.colours),
        ("color_primaries", &image.primaries),
        ("color_trc", &image.transfer),
    ];
    let hdr = [("colorspace", "bt2020nc"), ("color_primaries", "bt2020")];
    let told: Vec<_> = told
        .into_iter()
        .filter_map(|(name, value)| {
            let usual = || {
                hdr.iter()
                    .find(|(other, _)| image.is_hdr() && *other == name)
            };
            let value = value
                .as_deref()
                .or_else(|| usual().map(|(_, value)| *value))?;
            Some(format!("{name}={value}"))
        })
        .collect();
    if !told.is_empty() {
        filters.push(format!("setparams={}", told.join(":")));
    }
    if new.loses_hdr {
        // In light rather than in colours. What is brighter than white is brought closer to
        // it little by little, and the rest keeps its light: the image would otherwise be
        // grey, or dark.
        filters.push(format!(
            "zscale=w={width}:h={height}:t=linear:npl={WHITE},format=gbrpf32le,zscale=p=bt709,\
             tonemap=mobius:param=0.6:peak=4.93:desat=0,zscale=t=bt709:m=bt709:p=bt709:r=tv"
        ));
    } else if !new.format.image.deep && has_more_colours(image) {
        filters.push(format!(
            "zscale=w={width}:h={height}:p=bt709:t=bt709:m=bt709:r=tv"
        ));
    } else {
        let matrix = match image.colours.as_deref() {
            Some("gbr") if image.is_hdr() => ":out_color_matrix=bt2020nc",
            _ if is_old(image) => ":out_color_matrix=bt709",
            _ => "",
        };
        filters.push(format!("scale={width}:{height}{matrix}:out_range=tv"));
    }
    Some(filters.join(","))
}

/// Whether its colours are coded as before HD, or not as those of a video.
fn is_old(image: &Image) -> bool {
    matches!(
        image.colours.as_deref(),
        Some("smpte170m" | "bt470bg" | "fcc" | "smpte240m" | "gbr")
    )
}

/// Than an ordinary screen shows: the image would be dull without a conversion.
fn has_more_colours(image: &Image) -> bool {
    matches!(
        image.primaries.as_deref(),
        Some("bt2020" | "smpte431" | "smpte432")
    )
}
