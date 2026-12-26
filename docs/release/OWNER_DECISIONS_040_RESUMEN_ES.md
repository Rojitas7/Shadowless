# Shadowless 0.4.0: decisiones pendientes del propietario (6-9), resumen en español

2026-12-13. Es un resumen técnico, **no una opinión legal**. El detalle está en `OWNER_DECISIONS_040.md`, `LICENCE_STATUS_040.md` y `SOURCE_DISTRIBUTION_040.md`.

## Decisión 6: alcance de licencia y entrega del código fuente
- **Qué significa.** Los binarios llevan componentes GPL-2.0-o-posterior, GPL-3.0, LGPL y MPL: FFmpeg con x264/x265, mpv, GSR, OBS y libmpv. Publicarlos obliga a ofrecer el código fuente correspondiente exacto en el mismo lugar de descarga. Tú decides bajo qué alcance (por ejemplo, el conjunto distribuido como GPL-3.0) y con qué método de entrega: archivo de fuentes junto a cada binario, sin oferta escrita.
- **Por qué importa.** Es la condición que permite redistribuir. Si se publica un binario sin su fuente exacta, se incumple la licencia desde el primer día.
- **Recomendación.** Entrega directa: se publican los tres archivos de fuentes (común, Linux y Windows) junto a los binarios, con las sumas SHA-256 enlazadas a los digests exactos del candidato. Las fuentes se regeneran para los candidatos finales (ver "Corrección técnica" abajo).
- **¿Bloquea la publicación?** Sí, para publicar públicamente. No bloquea las pruebas físicas.
- **Requiere asesoría legal.**
  - Si el AppImage o el instalador en conjunto puede distribuirse como GPL-3.0, y si la cadena "o posterior" se sostiene para cada componente GPL-2.0.
  - Si la excepción de la biblioteca de ejecución de GCC se aplica a esta combinación.
  - La reemplazabilidad LGPL dentro de un AppImage y de un instalador. En particular, libfuse está enlazado estáticamente en el runtime.
  - libdvdcss dentro de libmpv en Windows (elusión de protección, DMCA/UE).
  - Patentes de códecs (H.264, HEVC, AAC) y licencias de las cabeceras SDK de NVIDIA, AMF y oneVPL.
  - Términos de redistribución de .NET. Los DLL de VC++ ya no se incluyen (decisión 4).

## Decisión 7: actualizaciones dentro de la app
- **Qué significa.** 0.4.0 no tiene actualizador público activado (`public-updates` está apagado). U1/U3 siguen abiertos: el actualizador verifica una suma de la misma release, no un manifiesto firmado. Pasar de 0.4.0 a 0.4.x será una descarga manual.
- **Por qué importa.** Un actualizador sin manifiesto autenticado es un vector de suplantación. Desactivarlo no afecta a la migración desde 0.3.
- **Ojo.** Los clientes 0.3 existentes **sí** se actualizarán solos a 0.4.0 en cuanto exista una release pública con los nombres de asset esperados. Ver `PUBLICATION_SEQUENCE_040.md`.
- **Recomendación.** Mantenerlo desactivado en 0.4.0 y diseñar el manifiesto firmado para 0.4.1.
- **¿Bloquea la publicación?** No. Recomiendo decir "sí, mantener desactivado".
- **Requiere asesoría legal.** No.

## Decisión 8: ¿bastan las pruebas físicas para aprobar cada plataforma?
- **Qué significa.** CI y el laboratorio aislado no prueban la captura real de juegos, la codificación por hardware ni los dispositivos de audio físicos. Solo tus pruebas en hardware real lo hacen.
- **Recomendación.** Aprobar cada plataforma por separado cuando su hoja de `OWNER_ACCEPTANCE_040.md` pase sobre el hash exacto. Deben anotarse el sistema (Win10/Win11) y los resultados. Windows 10 se aprueba con sus límites declarados: sin aislamiento por aplicación y sin exclusiones.
- **¿Bloquea la publicación?** Sí, cada plataforma hasta que pase su hoja.
- **Requiere asesoría legal.** No.

## Decisión 9: ¿qué artefactos exactos se publican y cuándo?
- **Qué significa.** Decides qué binarios (AppImage Linux y Setup/Portable Windows) pasan a ser públicos, con qué tag, y si las dos plataformas salen juntas.
- **Recomendación.** Publicar cada plataforma solo cuando:
  1. su prueba física pasó (decisión 8);
  2. las fuentes coincidentes están listas (decisión 6);
  3. las notas de versión están revisadas.
  
  Se hace primero como **borrador** (invisible para todos los clientes) y se publica después siguiendo `PUBLICATION_SEQUENCE_040.md`. Windows se limita a Setup y Portable; la Store se queda en 0.3.
- **¿Bloquea la publicación?** Sí: es la autorización misma.
- **Punto nuevo que debes decidir (técnico, no legal).** El AppImage contiene `shadowless-input-setup` (acceso a entrada con pkexec). Por la GPL, su código fuente debe publicarse con el binario. Ese código está marcado como "protegido" (la auditoría de publicación bloquea su redacción en destinos públicos). Opciones:
  - (a) aceptar publicarlo con 0.4.0, porque su revisión ya terminó;
  - (b) publicar un AppImage sin esa herramienta. Requiere una nueva build y nuevas pruebas.

  Sin esta decisión no se puede publicar la fuente de Linux.

## Corrección técnica ya hecha (no requiere tu decisión)
Los archivos de fuentes de RC13 llevaban revisiones del proyecto obsoletas: Linux `18e7636` (RC12) y Windows `654670f` (run 13). Se re-fijaron contra los binarios finales (Linux RC14 `ef86337`, Windows mirror `7dabf52`) y se re-ensamblaron. Están en `release-staging/0.4.0/source/`. Los archivos viejos se borraron.

## Defectos corregidos esta noche (RC13 ya no es candidato)
- **En Linux, la pista `PC (other)` grababa silencio** desde el parche 0414: se perdían los sonidos sin app identificable y las apps por encima del límite. Parche 0416 lo corrige. Lo detectó el laboratorio aislado (escenario 11), no una prueba tuya.
- **Una app excluida podía entrar en PC al superar 64 apps.** Parche 0415 lo impide.
- **El colector de diagnósticos de Windows nunca arrancaba.** Lo detectó la prueba de Setup en CI y está corregido.
