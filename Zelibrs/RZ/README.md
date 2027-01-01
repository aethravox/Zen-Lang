# RZ (`v0.2.0`)

Librería de red nativa de Zen (`zen_rz`): endpoints TCP/UDP, cliente HTTP/1.1, decodificador `Transfer-Encoding: chunked`, parseo de URLs y emisor LLVM IR de sockets multiplataforma (Linux x86_64/arm64, POSIX/Android, Windows WinSock2).

## Instalación

```bash
mazen add zen_rz ruta "../Zelibrs/RZ"
```

O en `Make.mz`:

```mz
dep zen_rz ruta "../Zelibrs/RZ"
```

## Estructura

```
RZ/
├── Make.mz
├── mod.zen             # Endpoint, UrlRZ, RespuestaHttpRZ, HTTP/1.1, IPv4 y cliente TCP
├── plataforma_rz.zen   # Utilidades de escape shell y normalización de targets (sin dependencias internas de src/)
├── http_cliente.zen    # Headers insensibles a mayúsculas, conversión hex y decodificador chunked
├── sockets_ir.zen      # Emisión LLVM IR para Linux arm64, POSIX/Android, Windows WinSock2 y stub documentado WASM
├── README.md
└── pruebas/
    └── test_rz.zen
```

## API principal

- **Red y HTTP (`mod.zen`)**: `endpoint_tcp`, `endpoint_udp`, `endpoint_valido`, `formatear_endpoint`, `estado_http_texto_rz`, `construir_respuesta_http`, `construir_peticion_http_rz`, `parsear_url_rz`, `parsear_respuesta_http_rz`, `empacar_ipv4_entero_rz`, `http_get_rz`, `probar_tcp_rz`.
- **Utilidades HTTP (`http_cliente.zen`)**: `rz_obtener_header`, `rz_hex_a_entero`, `rz_decodificar_chunked`.
- **IR multi-target (`sockets_ir.zen`)**: `emitir_sockets_target_ir`, `emitir_sockets_linux_x64_ir`, `emitir_sockets_linux_arm64_ir`, `emitir_sockets_posix_libc_ir`, `emitir_sockets_windows_winsock_ir`.

## Notas de plataforma

- `windows-x86_64` genera declaraciones/wrappers WinSock2 (`ws2_32.lib`).
- `wasm32` no expone sockets TCP/UDP crudos en el sandbox estándar, por lo que `emitir_sockets_stub_ir` devuelve un stub documentado.

## Pruebas

```bash
zen vm pruebas/test_rz.zen
```
