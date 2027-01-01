#!/usr/bin/env bash
# Run in the release asset directory. Only the publish job receives this key.
set -euo pipefail
: "${DRAFTNOOK_UPDATE_KEY:?Set the DRAFTNOOK_UPDATE_KEY Actions secret to the Ed25519 PEM key.}"
public="$(dirname "$0")/../crates/draftnook-app/assets/update-key.b64"
umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
printf '%s\n' "$DRAFTNOOK_UPDATE_KEY" > "$work/private.pem"
unset DRAFTNOOK_UPDATE_KEY
openssl pkey -in "$work/private.pem" -pubout -outform DER -out "$work/public.der"
# Ed25519 SubjectPublicKeyInfo ends with the raw 32-byte key embedded in the app.
tail -c 32 "$work/public.der" | openssl base64 -A | grep -Fxq "$(cat "$public")" || {
    echo 'Update key does not match the public key in DraftNook.' >&2
    exit 1
}
openssl pkeyutl -sign -inkey "$work/private.pem" -rawin -in SHA256SUMS.txt -out "$work/signature"
openssl pkeyutl -verify -pubin -keyform DER -inkey "$work/public.der" \
    -rawin -in SHA256SUMS.txt -sigfile "$work/signature"
cp "$work/signature" SHA256SUMS.txt.sig
