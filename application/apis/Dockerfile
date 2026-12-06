# atlas-api, atlas-jobs and the spokes' apis in one image, for application/local's compose, which runs each from
# /apps/<name>. The context is apis/, so the builds can see atlas-shared. They build one after another into one target
# directory, so they share what they have in common, and cargo's registry and the target directory are cache mounts, so
# a rebuild only compiles what changed. CARGO_BUILD_JOBS keeps the build inside docker's memory
FROM rust:alpine AS build
RUN apk add -q musl-dev
ENV CARGO_BUILD_JOBS=4
WORKDIR /apis
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/target \
    mkdir /apps && for crate in atlas-api atlas-jobs atlas-data-api atlas-business-api atlas-soulmates-api; do \
      (cd $crate && cargo build --target-dir /target) && cp /target/debug/$crate /apps/ || exit 1; \
    done

FROM alpine
RUN apk add -q ca-certificates
COPY --from=build /apps /apps
