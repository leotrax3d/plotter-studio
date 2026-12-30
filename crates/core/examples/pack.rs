//! Verpackt eine G-Code-Datei: `pack EINGABE.gcode AUSGABE.bgcode`

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [input, output] = args.as_slice() else {
        eprintln!("pack EINGABE.gcode AUSGABE.bgcode");
        return;
    };
    let text = std::fs::read_to_string(input).expect("lesbare Datei");
    let file = plotter_core::gcode::bgcode::pack(&text, 60.0, "").expect("verpackt");
    println!("{} -> {} Byte", text.len(), file.len());
    std::fs::write(output, file).expect("geschrieben");
}
