//! The window / taskbar icon, drawn in code: a yellow lightning bolt on a dark rounded square
//! with a few circuit traces.

const N: usize = 64;

fn inside_poly(px: f32, py: f32, poly: &[(f32, f32)]) -> bool {
    let mut c = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = poly[i];
        let (xj, yj) = poly[j];
        if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    let (qx, qy) = (a.0 + t * dx, a.1 + t * dy);
    ((px - qx).powi(2) + (py - qy).powi(2)).sqrt()
}

pub fn rgba() -> (Vec<u8>, u32, u32) {
    let bolt = [(36.0, 4.0), (14.0, 36.0), (29.0, 36.0), (24.0, 60.0), (50.0, 26.0), (35.0, 26.0), (42.0, 4.0)];
    let traces = [((4.0, 18.0), (16.0, 18.0)), ((48.0, 46.0), (60.0, 46.0)), ((6.0, 50.0), (18.0, 50.0))];
    let pads = [(16.0, 18.0), (48.0, 46.0), (18.0, 50.0)];
    let mut out = vec![0u8; N * N * 4];
    const SS: usize = 4; // supersampling
    for y in 0..N {
        for x in 0..N {
            let mut acc = [0.0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let px = x as f32 + (sx as f32 + 0.5) / SS as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SS as f32;
                    // rounded square background
                    let r = 13.0;
                    let cx = px.clamp(r, N as f32 - r);
                    let cy = py.clamp(r, N as f32 - r);
                    let inside_bg = (px - cx).powi(2) + (py - cy).powi(2) <= r * r;
                    let mut col = [0.0, 0.0, 0.0, 0.0];
                    if inside_bg {
                        let g = py / N as f32;
                        col = [30.0 + 8.0 * g, 34.0 + 8.0 * g, 46.0 + 10.0 * g, 255.0];
                        for (a, b) in traces {
                            if seg_dist(px, py, a, b) < 1.6 {
                                col = [70.0, 150.0, 230.0, 255.0];
                            }
                        }
                        for (qx, qy) in pads {
                            if (px - qx).powi(2) + (py - qy).powi(2) < 9.0 {
                                col = [70.0, 150.0, 230.0, 255.0];
                            }
                        }
                        if inside_poly(px, py, &bolt) {
                            col = [255.0, 206.0, 60.0, 255.0];
                        }
                    }
                    for k in 0..4 {
                        acc[k] += col[k];
                    }
                }
            }
            let i = (y * N + x) * 4;
            let n = (SS * SS) as f32;
            let a = acc[3] / n;
            for k in 0..3 {
                // un-premultiply the averaged colour
                out[i + k] = if a > 0.0 { (acc[k] / n * 255.0 / a).min(255.0) as u8 } else { 0 };
            }
            out[i + 3] = a as u8;
        }
    }
    (out, N as u32, N as u32)
}
