use std::{
    f64::consts::TAU,
    fs::File,
    io::{self, BufWriter, Write},
};

use ldac_core::{
    Rate,
    encode::{Quality, Stereo},
};

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let output = args.next();
    let rate = args
        .next()
        .and_then(|arg| arg.parse().ok())
        .and_then(Rate::from_hertz);
    let quality = args
        .next()
        .and_then(|arg| arg.parse().ok())
        .and_then(Quality::from_kbps);
    let (Some(output), Some(rate), Some(quality), None) = (output, rate, quality, args.next())
    else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: ldac-lab <fixture.ldac> <44100|48000|88200|96000> <330|660|990>",
        ));
    };
    let mut file = BufWriter::new(File::create(output)?);
    let mut encoder = Stereo::new(rate, quality);
    let hop = usize::from(rate.samples_per_channel());
    let sample_rate = rate.hertz() as usize;
    let mut left = [0.0; 256];
    let mut right = [0.0; 256];
    for offset in (0..sample_rate + hop).step_by(hop) {
        for index in 0..hop {
            let sample = offset + index;
            let phase = TAU * sample as f64 / sample_rate as f64;
            let amplitude = if sample < sample_rate { 0.25 } else { 0.0 };
            left[index] = amplitude * (phase * 440.0).sin();
            right[index] = amplitude * (phase * 997.0).sin();
        }
        let packet = encoder
            .encode(&left[..hop], &right[..hop])
            .map_err(|error| io::Error::other(format!("{error:?}")))?;
        file.write_all(&packet)?;
    }
    file.flush()
}
