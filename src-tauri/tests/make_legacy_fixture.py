"""Writes legacy-locked.bin the way the old app does, using real libsodium (pip install pynacl)."""
import hashlib, json, pathlib
from nacl.pwhash import argon2i
from nacl.secret import SecretBox

HEADER = b"Roblox Account Manager created by ic3w0lf22 @ github.com ......."
accounts = [
    {"Valid": True, "SecurityToken": "COOKIE_A", "Username": "builderman", "LastUse": "2024-01-01T00:00:00", "Group": "Default", "UserID": 156, "Fields": {}, "Alias": "Utama", "Description": "", "Password": ""},
    {"Valid": True, "SecurityToken": "COOKIE_B", "Username": "alt", "LastUse": "2024-01-01T00:00:00", "Group": "Alts", "UserID": 42, "Fields": {}, "Alias": "", "Description": "catatan", "Password": ""},
]
salt, nonce = bytes(range(16)), bytes(range(24))
key = argon2i.kdf(32, hashlib.sha512(b"hunter2").digest(), salt, argon2i.OPSLIMIT_MODERATE, argon2i.MEMLIMIT_MODERATE)
sealed = SecretBox(key).encrypt(json.dumps(accounts).encode(), nonce).ciphertext
pathlib.Path(__file__).with_name("legacy-locked.bin").write_bytes(HEADER + salt + nonce + sealed)
