# ZConv — Conversor Rust → Zen en Zen puro

Librería y CLI independiente escrita 100% en Zen (sin ampliar `src_rust/`) para migrar código Rust núcleo hacia Zen en **español** o **inglés**.

## Qué convierte automáticamente
- `fn` / `pub fn` (incluye `fn main()` → `funcion principal() -> entero:` / `fn main() -> int:`)
- `struct`, `enum`, `trait`, `impl` (convierte `self` / `&self` / `&mut self` usando el tipo del `impl`)
- `let` / `let mut` / `const` / `static` con inferencia básica cuando falta tipo
- `if` / `else if` / `else`, `while`, `loop`, `for x in a..b`, `match`, `return`, `break`, `continue`
- Tipos núcleo: `i8..i128`/`u8..u128`/`isize`/`usize` → `entero`/`int`, `f32`/`f64` → `decimal`/`float`, `bool` → `booleano`/`bool`, `String`/`&str`/`char` → `texto`/`string`, `Vec<T>`/`&[T]` → `lista`/`list`, `HashMap`/`BTreeMap` → `mapa`/`map`, `()` → `vacio`/`void`
- Referencias (`&T`, `&mut T`, `&'a T`) y lifetimes genéricos simples (`<'a, T>` → `<T>`)
- Expresiones comunes: `&&`/`||`/`!`, `true`/`false`, `println!`/`eprintln!` → `mostrar`/`print`, `vec![]`/`Vec::new()` → `[]`, `.len()`, `.push()`, `.pop()`, `.clone()`, `.to_string()`, `.as_str()`
- `unsafe { ... }` → bloque `manual:` con nota `# TODO(zconv)`
- Atributos `#[...]`, `use ...`, `async fn`, `.await` y macros complejas quedan documentados con `# TODO(zconv): ...` para revisión manual

## Uso CLI
```bash
# Convertir un archivo Rust a Zen en español (genera archivo.zen)
zconv main.rs

# Convertir a Zen en inglés y escribir en una ruta específica
zconv main.rs -o salida.zen --en

# Imprimir el resultado por consola sin escribir archivo
zconv main.rs --stdout

# Convertir toda una carpeta de forma recursiva
zconv mi_crate/ -o salida_zen/
```

## Uso como librería
`Zelibrs/zconv/Main.zen` registra el módulo `"ZConv"` y expone:
- `convertir_rust_a_zen(codigo_rs: texto, modo_es: booleano) -> ResultadoZConv`
- `convertir_archivo_rust(ruta_rs: texto, ruta_zen: texto, modo_es: booleano) -> ResultadoZConv`
