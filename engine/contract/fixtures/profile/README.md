Synthetic profile sources for tests and screenshots. Companies, people and repos are invented.
`linkedin/` mirrors the official LinkedIn data export layout (Positions.csv, Skills.csv).
`github-repos.json` mirrors the GitHub `users/<name>/repos` API response (fields used: name, html_url, language, fork, archived, private).
Real exports live only on laptop-1 in a local data dir outside this repo and never enter git.
`github-repos-manifests.json` adds the optional `topics` (GitHub API) and `manifests` (file path -> text, as fetched by
`scripts/github-manifests.py`) fields that the importer reads beyond the primary language.
`cv-claims.md` mirrors a sourced CV claims table (`| # | Claim | Source / evidence |`).
