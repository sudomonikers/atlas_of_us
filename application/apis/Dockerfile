# atlas-api, atlas-jobs and the spokes' apis in one image, for application/local's compose, which runs each from
# /apps/<name>. The context is apis/, the Cargo workspace, which builds every crate at once into one target directory,
# so what they have in common compiles once. Cargo's registry and the target directory are cache mounts, so a rebuild
# only compiles what changed. CARGO_BUILD_JOBS keeps the build inside docker's memory
FROM rust:alpine AS build
RUN apk add -q musl-dev
ENV CARGO_BUILD_JOBS=4
WORKDIR /apis
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/target \
    cargo build --workspace --target-dir /target && mkdir /apps && \
    for crate in atlas-api atlas-jobs atlas-data-api atlas-business-api atlas-soulmates-api; do cp /target/debug/$crate /apps/; done

FROM alpine
RUN apk add -q ca-certificates
COPY --from=build /apps /apps
