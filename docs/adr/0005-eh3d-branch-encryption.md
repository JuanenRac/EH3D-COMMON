# 0005. Encrypting one branch of a project

Status: accepted.

## Context

The record of a branch had room for an encryption (algorithm, key identifier, parameters) and reading an encrypted branch without its key was refused (`EH3D-PKG-023`), but nothing could write one. A person who shares a project with a maker may want one branch (a design they do not want to give away) closed, with the rest open.

## Decision

1. **Crates already in the dependency tree only.** Argon2id (the function that already protects key files) makes the key from the password, and XChaCha20-Poly1305 seals each file. No crate was added. A key is derived with its own random salt for each encryption.
2. **Per file, whole file.** Every file of the branch is sealed on its own: `01 | nonce (24 bytes) | ciphertext | tag (16 bytes)`, with a random nonce for each file and each write. The associated data is a fixed label, the algorithm, the branch name and the path of the file, so a file moved to another name or another branch does not open. A file is sealed in memory, so it may not be larger than 256 MiB.
3. **The record says how, and nothing secret.** `branch.json` stays in clear (the container needs it) and holds `encryption`: the algorithm, the key identifier (a name the person gives, up to 64 characters of letters, digits and `-_.:`) and the parameters of the key derivation (`kdf`, memory, passes, lanes, salt). A made-up record with a cost above what a key file may ask is refused before anything is derived.
4. **What is not hidden.** The names and sizes of the files (plus 41 bytes each), their number and the record of the branch (program, format, version, dependencies). Hiding them would hide the branch from the checks that every program makes.
5. **The password is at least 12 characters**, as for keys, and is never taken from the command line (a terminal prompt or one line of the standard input). A wrong password and a damaged file give the same answer (`EH3D-PKG-023`): nothing is said about which.
6. **A clear save over an encrypted branch is refused** (`EH3D-PKG-023`), so a program that does not know the key cannot leave the branch open by writing it again. Saving it with the key (`BranchUpdate::encrypted`) is allowed; opening it in the clear again is a separate, deliberate call (`Project::decrypt_branch`).
7. **Signatures.** Encrypting changes the bytes of the branch, so a signature made before is not carried over. A signature made afterwards covers the ciphertext, and the signer needs no key.
8. **The seal and the encryption are different things**: the seal forbids writing and leaves everything readable; the encryption forbids reading and does not forbid writing a sealed update.

## Consequences

* Encrypting is not reproducible byte for byte (random salt and nonces); the tests check what is read back, not the bytes.
* A forgotten password cannot be recovered. The key identifier lets a person know which password to use; it is not a secret.
* The programs of the suite read the branches of others with `read_entry`, which refuses an encrypted one: a program that has the key reads it with `read_entry_decrypted`.
* No independent review of this construction has been done.
