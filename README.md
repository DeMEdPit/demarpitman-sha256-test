# demedpit.github.io/demarpitman-sha256-test

The published files of [demedpit.github.io/demarpitman-sha256-test](https://demedpit.github.io/demarpitman-sha256-test), and everything needed to rebuild them.
This repository holds only approved, published material. It is made by a build tool from a private
working repository; nothing here is edited by hand.

| Path | What it is |
|---|---|
| `docs/` | The site, exactly as served |
| `data/public.json` | The approved records the site is built from |
| `data/release.json` | Which release approved each record, with each record's fingerprint |
| `tool/` | The build tool: Rust, standard library only, no outside libraries |
| `SHA256SUMS` | The SHA-256 fingerprint of every file in `docs/` |

## Rebuild it yourself

You need Rust; `rust-toolchain.toml` names the exact version. From this folder:

```
cargo run --release --manifest-path tool/Cargo.toml -- rebuild .
cd rebuilt && sha256sum -c ../SHA256SUMS
```

The first command builds the site again from `data/` into `rebuilt/` and says whether it matches `docs/`.
The second checks every file against the published fingerprints. Every line should end in `OK`.

## Check the live site

```
cargo run --release --manifest-path tool/Cargo.toml -- verify https://demedpit.github.io/demarpitman-sha256-test
```

This downloads every file listed in `SHA256SUMS` from the live site and compares each with its
fingerprint. It needs `curl`. Every file should match. It checks the files the list names; it
cannot find other files a host may also serve. Use the `SHA256SUMS` in this repository, never
one downloaded from the site being checked.

## Check a single record

Each record's `sha256` in `data/release.json` is the SHA-256 of that record as it appears in
`data/public.json`, with a `key` field added (for example `"key": "work:an-example-work"`),
written as JSON with no spaces or line breaks and object keys sorted by their UTF-8 bytes.
The same fingerprints appear in the site's `works.json`, and on each work's page.

Each work's record is also served in exactly that form beside its page, as `w/<id>/record.json`.
Its SHA-256 is the fingerprint shown on the page:

```
sha256sum docs/w/an-example-work/record.json
```

## What the records claim

Every record was approved by the owner, in the release named in `data/release.json`. An on-chain
address appears only with a note saying how it was checked on chain. Links between works are
shown only where the relationship itself was approved; works that merely share a tag are not
claimed to be related.
