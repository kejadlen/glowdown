# syntax=docker/dockerfile:1

# The release workflow's static musl builds, unpacked to dist/amd64 and dist/arm64. Nothing
# compiles here, so building for another architecture needs no emulation.
FROM gcr.io/distroless/static-debian13:nonroot@sha256:8ce6dd87e9823c5b48dcfb2c8604714ccb351ce59607327bcc4957448da279b5
ARG TARGETARCH
LABEL org.opencontainers.image.source="https://github.com/kejadlen/glowdown"
LABEL org.opencontainers.image.description="Plays 3D effects on mapped LEDs as Home Assistant says, over MQTT"
COPY dist/${TARGETARCH}/firmament-server /usr/local/bin/firmament-server
ENV FIRMAMENT_MAP=/data/leds.csv
ENTRYPOINT ["/usr/local/bin/firmament-server"]
CMD ["serve"]
