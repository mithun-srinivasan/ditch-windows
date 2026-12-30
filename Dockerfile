# syntax=docker/dockerfile:1
# A disposable place to try the demo. It has no access to your files.
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release --locked

FROM restic/restic:0.19.1 AS restic

FROM debian:bookworm-slim
RUN useradd --create-home --uid 10001 demo
COPY --from=restic /usr/bin/restic /usr/local/bin/restic
COPY --from=build /src/target/release/ditch-windows /usr/local/bin/ditch-windows
ENV TERM=xterm-256color COLORTERM=truecolor
USER demo
WORKDIR /home/demo
ENTRYPOINT ["ditch-windows"]
CMD ["demo"]
