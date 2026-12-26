#!/usr/bin/env bash
# Собирает tdjson.dll для Windows x64 на Linux через MinGW-w64 (Ubuntu: mingw-w64 cmake gperf php git).
# Результат: $B/out/tdjson.dll и libwinpthread-1.dll. Положи их рядом с shellplus.exe.
set -euo pipefail
B=${1:-$PWD/tdbuild}
P=$B/prefix
mkdir -p "$B" "$P/lib" "$P/include" "$B/out"
cd "$B"
[ -d zlib ] || git clone --depth 1 -b v1.3.1 https://github.com/madler/zlib.git
[ -d openssl ] || git clone --depth 1 -b openssl-3.0.15 https://github.com/openssl/openssl.git
[ -d td ] || git clone --depth 1 https://github.com/tdlib/td.git

cat > "$B/toolchain.cmake" <<TC
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR x86_64)
set(CMAKE_C_COMPILER x86_64-w64-mingw32-gcc-posix)
set(CMAKE_CXX_COMPILER x86_64-w64-mingw32-g++-posix)
set(CMAKE_RC_COMPILER x86_64-w64-mingw32-windres)
set(CMAKE_FIND_ROOT_PATH /usr/x86_64-w64-mingw32 $P)
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE ONLY)
TC

(cd zlib && make -f win32/Makefile.gcc PREFIX=x86_64-w64-mingw32- -j"$(nproc)" libz.a && cp libz.a "$P/lib/" && cp zlib.h zconf.h "$P/include/")
(cd openssl && ./Configure mingw64 no-shared no-tests --cross-compile-prefix=x86_64-w64-mingw32- --prefix="$P" --libdir=lib && make -j"$(nproc)" build_libs && make install_dev)
(cd td && mkdir -p native && cd native && cmake -DCMAKE_BUILD_TYPE=Release -DTD_GENERATE_SOURCE_FILES=ON .. && cmake --build . -j"$(nproc)")
(cd td && mkdir -p win && cd win && cmake -DCMAKE_BUILD_TYPE=Release -DCMAKE_TOOLCHAIN_FILE="$B/toolchain.cmake" \
  -DOPENSSL_ROOT_DIR="$P" -DOPENSSL_USE_STATIC_LIBS=TRUE -DZLIB_ROOT="$P" -DZLIB_LIBRARY="$P/lib/libz.a" -DZLIB_INCLUDE_DIR="$P/include" \
  -DCMAKE_SHARED_LINKER_FLAGS="-static-libgcc -static-libstdc++" -DTD_ENABLE_LTO=OFF .. && cmake --build . --target tdjson -j3)
x86_64-w64-mingw32-strip -o "$B/out/tdjson.dll" td/win/libtdjson.dll
cp /usr/x86_64-w64-mingw32/lib/libwinpthread-1.dll "$B/out/"
echo "Готово: $B/out"
