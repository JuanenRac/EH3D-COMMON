The rows of the codes of packages, copied from `registry/EH3D-PKG.md` of EH3D-DOCS.

| EH3D-PKG-001 | Invalid entry name | An entry name that is empty, absolute, longer than the limit, contains `\`, `:`, a control character, an empty part, `.` or `..`, is not valid UTF-8, is not in Unicode normal form C, has a part that ends with a dot or a space or is a Windows device name (`CON`, `NUL`, `COM1`, ...), or has non-ASCII characters without the UTF-8 flag (bit 11). | reader, writer |
| EH3D-PKG-002 | Duplicate entry name | Two names that are equal, or equal once letter case and Unicode form are ignored (they would collide on Windows and macOS). | reader, writer |
| EH3D-PKG-003 | Link, device or special entry | A symbolic link, a device or any entry that is not a regular file. | reader |
| EH3D-PKG-004 | Explicit directory entry | A directory entry (the folders are implied by the names). | reader |
| EH3D-PKG-005 | ZIP64 records not allowed | ZIP64 records when the preset does not allow them. | reader |
| EH3D-PKG-006 | Encrypted entry or compression method not allowed | An encrypted entry, or a compression method outside the list of the preset. | reader |
| EH3D-PKG-007 | Damaged archive | A wrong CRC, a truncated archive, data after the end of the archive, a damaged central directory, or an entry whose size differs from the announced one. | reader |
| EH3D-PKG-008 | General-purpose flags not allowed | Flags other than bit 11 (UTF-8 names) and, when reading, bit 3 (data descriptor). | reader |
| EH3D-PKG-009 | Entry outside the allowed roots or required entry missing | A name outside the required entries, the allowed roots and the extension folders, or a required entry other than `integrity.json` that is missing. | reader, writer |
| EH3D-PKG-010 | Integrity record missing, incomplete or different | `integrity.json` is missing, does not list every other entry, or names an entry with a different size or SHA-256. | reader |
| EH3D-PKG-011 | Limit exceeded | More entries, more total bytes or a larger entry than the preset allows, or a read into memory larger than the call allows. | reader, writer |
| EH3D-PKG-012 | Time or memory budget exceeded | The decompression took longer than the time budget, or a read into memory would exceed the memory budget. | reader |
| EH3D-PKG-013 | Format version newer than supported | The format version has a newer major, or the same major and a newer minor than the reader knows (where the preset refuses newer minors). The version is checked before the roots. | reader |
| EH3D-PKG-014 | Atomic replacement failed | The temporary file could not replace the target after the bounded retries (an antivirus scanner, an indexer or a cloud-sync client may hold a file for a moment). The target is left exactly as it was. | writer |
| EH3D-PKG-015 | Branch or project record missing or invalid | `project.json`, a `branch.json` or an optional record (metadata, index of documents, report of a conversion) is missing, malformed, inconsistent with the files or with the index of the project. | project reader, writer |
| EH3D-PKG-016 | Branch content hash differs from its record | The SHA-256 of the files of a branch is not the content hash that its record or the index of the project states. | project reader |
| EH3D-PKG-017 | Write to a branch of another application refused | A program tried to write a branch that it does not own (the shared branches `common` and `docs/project` excepted). | project writer |
| EH3D-PKG-018 | Reference between branches invalid or dangling | A dependency is malformed, points to the branch itself or to a branch that is not in the file, or a branch that was asked for is not there. | project reader, writer |
| EH3D-PKG-019 | Derived data out of date | A branch was derived from a state of another branch that has changed since. A warning: the file is valid and the derived data can be updated. | project reader |
| EH3D-PKG-020 | Branch or project sealed read-only | A write to a branch or to a project that carries a seal. | project writer |
| EH3D-PKG-021 | Signature does not verify | The signature of a branch or of the project is not correct for its record and key. | project reader |
| EH3D-PKG-022 | Signature required but missing or its key unknown | A signature was required and there is none, no verifier was given, or the key or algorithm is not known. | project reader |
| EH3D-PKG-023 | Branch encrypted and its key not available | A branch is stored encrypted and cannot be read without its key; it is kept and can be extracted as it is. | project reader |
| EH3D-PKG-024 | Branch format version newer than supported | The format of a branch is newer than the program that opens it supports. Only that branch is affected. | project reader |
| EH3D-PKG-025 | File changed on disk since it was read | Another program saved the project, or took it away, after it was read: nothing is written over it. The program offers to read it again or to save under another name. | project writer |
| EH3D-PKG-026 | Signature there already and its replacement not agreed | Signing would put another signature over one that is there and nobody agreed to replace it. | project writer |
| EH3D-PKG-027 | Name that some systems cannot hold or that misleads | A name of an entry or of an attachment that some system cannot hold, or that shows something else than it is. A warning: a file that has such a name is read; a writer adds no new one. | project reader |
| EH3D-PKG-028 | Records of manufacture that do not agree | Records of manufacture that cannot all be true, for instance a unit that passed with a value outside its limits. A warning. | project reader |
| EH3D-PKG-029 | Extensions are not those the project signature names | The `x-` folders of the file are not those listed in what the signature of the project covers. A warning. | project reader |
| EH3D-PKG-030 | Preview that cannot be used | The preview picture named by `common/meta/meta.json` is missing or cannot be used. A warning. | project reader |
| EH3D-PKG-031 | Encryption that this version cannot open | The record of the encryption of a branch, or one of its encrypted files, has a form that this version cannot open. A warning when the file is opened; to decrypt the branch is refused with 015. | project reader |
| EH3D-PKG-032 | Attachment inside whose identifier is not that of its content | The parts of an attachment stored in the project are not together the content of its identifier. A warning when the file is opened; to hand the attachment over is refused with 015. | project reader |
| EH3D-PKG-033 | Bytes after the end of the compressed data of an entry | The compressed size of an entry counts bytes after the end of its deflate stream. A warning: they are not used, and a writer leaves them out. | project reader |
