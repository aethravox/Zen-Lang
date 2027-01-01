# cripto (`v0.2.0`)

Criptografía, hashes y codificación en Zen puro: SHA-256 (FIPS 180-4), HMAC-SHA256, CRC-32 (IEEE 802.3), Adler-32, FNV-1a, DJB2, Hex, Base64, Base64URL y comparación en tiempo constante.

## Instalación

```bash
mazen add cripto ruta "../Zelibrs/cripto"
```

O en `Make.mz`:

```mz
dep cripto ruta "../Zelibrs/cripto"
```

## Estructura

```
cripto/
├── Make.mz
├── mod.zen        # FNV-1a, DJB2, Hex, Base64 encode/decode, comparar_tiempo_constante
├── sha256.zen     # FIPS 180-4 SHA-256 y HMAC-SHA256 en Zen puro
├── crc32.zen      # CRC-32 IEEE 802.3, Adler-32 y Base64URL
├── README.md
└── pruebas/
    └── test_cripto.zen
```

## API principal

- **SHA-256 / HMAC (`sha256.zen`)**: `sha256_bytes`, `sha256_texto`, `hmac_sha256_texto`.
- **Checksums y URL-safe (`crc32.zen`)**: `crc32_texto`, `adler32_texto_c`, `base64url_codificar_texto`.
- **Hashes rápidos y codificación (`mod.zen`)**: `fnv1a_32_texto`, `djb2_hash_texto`, `entero_a_hex`, `texto_a_hex`, `hex_a_texto`, `base64_codificar_texto`, `base64_decodificar_texto`, `comparar_tiempo_constante`.

## Ejemplo

```zen
importar "../mod.zen"

funcion principal() -> entero:
    mostrar "SHA256(abc) = " + sha256_texto("abc")
    mostrar "CRC32(123456789) = " + entero_a_cadena(crc32_texto("123456789"))
    retornar 0
```

## Pruebas

```bash
zen vm pruebas/test_cripto.zen
```
