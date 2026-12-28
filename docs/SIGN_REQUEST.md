# Signing a package that a server prepared

EH3D-SERVER can prepare a package for a factory, but it never holds the secret key of the owner: it gives the bytes to sign and takes back the signature. `eh3d-project sign-request` makes that signature on the computer of the owner. A program with a window (EH3D-STUDIO) runs it as a separate command, so that neither the program nor the server reads the key.

Tried in the tests only, with keys and packages made by the tests.

## The order of a program

1. Read the public key: the second line of the `.pub` file of the owner (64 hexadecimal digits). Never read the file without `.pub`.
2. `POST .../fabrication/export/prepare` with the profile and `public_key` (see `docs/FABRICATION.md` of EH3D-SERVER). Save the whole answer, as it came, in a file.
3. Show the files, the branches that stay and the warnings, and ask the person.
4. Run the command:

   ```
   eh3d-project sign-request prepare.json --key owner.key --source product.eh3d --out sign.json --password-stdin --yes
   ```

   With `--password-stdin` the password of the key file is one line of the standard input; without it, it is asked at the terminal. It is never an argument of the command.
5. `POST .../fabrication/export/sign` with the body of `sign.json` (`{"export_id": "...", "signature": "..."}`). The answer is the signed package.

The request waits ten minutes on the server. A wrong signature can be made again; after that time, prepare the package again.

## Options

| Option | Meaning |
|---|---|
| `REQUEST` | The file with the answer of `export/prepare`, at most 32 MiB |
| `--key KEYFILE` | The secret key file of the owner, made by `keygen` |
| `--source FILE` | The `.eh3d` project the package was made from: the request is refused when it is for another project |
| `--out FILE` | Writes the answer here instead of the standard output; a file is never replaced |
| `--password-stdin` | The password of the key file is read from the standard input |
| `--yes` | Signs; without it the command only shows what would be signed |

The summary goes to the standard error and the standard output holds only the answer. Every text that comes from the server is shown quoted, with its control characters escaped.

| Exit code | Meaning |
|---|---|
| 0 | Signed |
| 1 | Refused (not a request, not the record of a package, another key or project, wrong password, the file of `--out` exists) |
| 2 | Wrong use |
| 3 | Nothing signed: `--yes` was not given |

## What is signed, and what is not proven

The command does not sign any bytes a server likes. `to_sign` has to be the label `eh3d-project-signature-v1`, a line break and the canonical JSON of the record of a project without its `signature`; `algorithm` has to be `ed25519` and `key_id` the identifier of the key given. Signatures of lots, of branches and other messages are refused.

The signature covers the record: the identifier and name of the project and, for each branch of the package, the hash of its record, which covers its files. The list of files that is shown is what the server says: the command does not have the package and cannot check the list against the hashes. To check the package itself, open the signed file with `eh3d-project verify FILE --require-project-signature --pubkey owner.key.pub` and `eh3d-project info FILE` before it is sent. To depend on nothing the server says, make the package on the computer of the owner with `eh3d-project export`.

A library user does the same with `eh3d_project::signrequest::SignRequest`.
