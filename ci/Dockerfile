# Máy build trên Linux: Rust + mingw (ra file .exe cho Windows) + PowerShell (có sẵn trong ảnh .NET SDK) để chạy phat-hanh.ps1
FROM mcr.microsoft.com/dotnet/sdk:8.0
ENV RUSTUP_HOME=/opt/rustup CARGO_HOME=/opt/cargo PATH=/opt/cargo/bin:$PATH
RUN apt-get update \
 && apt-get install -y --no-install-recommends build-essential curl gcc-mingw-w64-x86-64 \
 && rm -rf /var/lib/apt/lists/*
# Jenkins chạy container bằng user của nó nên thư mục cargo phải ghi được
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
  | sh -s -- -y --no-modify-path --profile minimal -t x86_64-pc-windows-gnu \
 && chmod -R a+rwX /opt/cargo /opt/rustup
