#!/bin/sh
# Build the soulmates API for Lambda and push the code to the function terraform created (infrastructure/soulmates_hosting.tf).
# Needs docker running and AWS credentials.
set -eu
cd "$(dirname "$0")"

# static arm64 binary, built natively in alpine (musl). cargo's target dir lives in a docker volume
# because building through the macOS bind mount fails intermittently. apis/ is mounted, not just this crate, so the
# build can see ../atlas-shared
mkdir -p target/lambda
docker run --rm \
  -v "$PWD/..":/app \
  -v atlas-cargo-registry:/usr/local/cargo/registry \
  -v atlas-soulmates-api-target:/target \
  -e CARGO_PROFILE_RELEASE_STRIP=true \
  -w /app/atlas-soulmates-api \
  rust:alpine \
  sh -c 'apk add -q musl-dev && cargo build --release --target-dir /target && cp /target/release/atlas-soulmates-api /app/atlas-soulmates-api/target/lambda/bootstrap'

(cd target/lambda && rm -f bootstrap.zip && zip -q bootstrap.zip bootstrap)

# a config change (e.g. a terraform apply) may still be rolling out, and code updates are rejected until it's done
aws lambda wait function-updated-v2 --region us-east-1 --function-name atlas-soulmates-api
aws lambda update-function-code \
  --region us-east-1 \
  --function-name atlas-soulmates-api \
  --zip-file fileb://target/lambda/bootstrap.zip \
  --query 'LastUpdateStatus' --output text
aws lambda wait function-updated-v2 --region us-east-1 --function-name atlas-soulmates-api
echo "deployed"
