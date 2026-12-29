FROM rust:1-trixie
RUN apt-get update && apt-get install -y --no-install-recommends \
    libgstreamer1.0-dev \
    libgstreamer-plugins-base1.0-dev \
    libgstreamer-plugins-bad1.0-dev \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /repro
COPY . .
RUN cargo test --locked --no-run
CMD ["cargo", "test", "--locked"]
