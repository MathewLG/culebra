// spectral-norm escrito a mano en Rust idiomático, para comparar con el que genera Culebra.

fn a(i: usize, j: usize) -> f64 {
    1.0 / (((i + j) * (i + j + 1) / 2 + i + 1) as f64)
}

fn multiplicar_av(v: &[f64], av: &mut [f64]) {
    for (i, salida) in av.iter_mut().enumerate() {
        *salida = v.iter().enumerate().map(|(j, x)| a(i, j) * x).sum();
    }
}

fn multiplicar_atv(v: &[f64], atv: &mut [f64]) {
    for (i, salida) in atv.iter_mut().enumerate() {
        *salida = v.iter().enumerate().map(|(j, x)| a(j, i) * x).sum();
    }
}

fn multiplicar_atav(v: &[f64], atav: &mut [f64]) {
    let mut u = vec![0.0; v.len()];
    multiplicar_av(v, &mut u);
    multiplicar_atv(&u, atav);
}

fn main() {
    let n = 1000;
    let mut u = vec![1.0; n];
    let mut v = vec![0.0; n];
    for _ in 0..10 {
        multiplicar_atav(&u, &mut v);
        multiplicar_atav(&v, &mut u);
    }
    let vbv: f64 = u.iter().zip(&v).map(|(a, b)| a * b).sum();
    let vv: f64 = v.iter().map(|x| x * x).sum();
    println!("{}", vbv / vv);
}
