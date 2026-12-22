# Design: the server and the clients list projects and branches

Status: **the contract is written and tested here** (`eh3d_project::projectlist`: `list_folder`, `to_json`, `branches_json`, the codes of `NoteCode` and the schema `eh3d.project-list/1`). The server and the clients are other repositories and do not use it yet: the two calls below are still to be added to the server and the clients still have to draw the rows.

## The answer

`GET /api/v1/projects` answers `{"schema": "eh3d.project-list/1", "truncated": false, "projects": [...]}`. Each project is `{"file", "name", "id", "branches": [{"id", "app", "format", "app_version", "files", "hash", "codes"}], "warnings": []}`, or `{"file", "error": {"code", "message"}}` when it could not be read. `codes` holds `unknown`, `sealed`, `encrypted`, `signed` or `out_of_date`; a client refuses a `schema` it does not know and shows a code it does not know as the plain code. The answer of one project (`branches_json`) has `schema`, `id`, `name`, `branches` and `warnings`. A folder with more than 500 projects lists the first 500 by name and says `truncated`.

## What a person should see

A list of the `.eh3d` projects that the server knows, and for each project its branches with who wrote them, the format, the version of the program, whether the branch is signed, sealed or encrypted, and whether it is out of date because a source changed. The same list in the studio and in the phone and watch clients, in the eight languages.

## What the container already gives (this repository)

* `appbranch::list(path)` returns a `Listing` of rows (`id`, `app`, `format`, `app_version`, `files`, `hash`, `notes`) and the warnings; the notes already say `sealed`, `encrypted`, `OUT OF DATE` and `not known by name, kept as it is`. `eh3d-project info FILE --json` prints the same.
* `suiteview` and `suitetext` give the words of the window in the eight languages.
* A read never needs a key, and an encrypted branch is listed without opening it.

## The design

1. **The server never opens a branch that is encrypted.** It lists the record (`branch.json`: program, format, version, dependencies, `encryption` with the key identifier) and says `encrypted`; the key identifier tells the person which password to use. The server holds no password.
2. **One read-only call for the list** (`GET /api/v1/projects` and `GET /api/v1/projects/{id}/branches`), answered from `appbranch::list` over the files in the folder of projects of the server. It returns the rows above and no content of any file. The reading is bounded as the container is (size, number of entries) and a file that cannot be read is a row with the error code (`EH3D-PKG-0xx`) and not a failure of the whole list.
3. **No writes from the clients through the list.** Opening a project for editing is the work of the program that owns the branch; the list only shows and starts it.
4. **Clients draw rows, not formats.** The contract of the server carries the rows with the notes as codes (`sealed`, `encrypted`, `out_of_date`, `unknown`) and the clients translate them with their own tables in the eight languages (written without a native review), so a new note does not need a new text in the server.
5. **Out of date** is the same notice the programs show: a branch derived from another whose source changed (`Project::stale_refs`). It is a notice, not an error.
6. **Names.** Project names and branch names come from files: the clients show them as text and never as markup or as a path.

## Open decisions (default applied)

* Whether the server may list projects outside its own folder: **no**, only its folder.
* Whether the list is the same for every authenticated user: **yes** until the roles of the server exist.
* Whether a client may ask the server to extract a branch: **not in this design**.
