// Module boundary: prevent Go server ./... checks from visiting npm's
// third-party Go fixtures inside the independently built desktop client.
module github.com/mnema-xyz/talk-desktop/boundary

go 1.26.0
