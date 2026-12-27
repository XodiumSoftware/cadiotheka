## Contributing

Contributions are what make the open source community such an amazing place to learn, inspire, and create. Any
contributions you make are **greatly appreciated**.

If you have a suggestion that would make this better, please fork the repo and create a pull request. You can also open
an issue with the tag "enhancement".
Remember to give the project a star! Thanks again!

### Development workflow

Before submitting a pull request, run the same validation suite as CI:

```bash
just validate
```

Without `just`, the equivalent checks are:

```bash
cargo test --locked -p backend -p shared
cargo test --locked -p frontend --lib
(cd crates/frontend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features)
(cd crates/backend && cargo clippy --locked --all-targets --all-features)
(cd crates/backend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features)
cargo fmt --all -- --check
```

To run the web app locally, start the backend first and then the frontend:

```bash
# Terminal 1
cd crates/backend && npx wrangler dev

# Terminal 2
cd crates/frontend && trunk serve --port 8080
```

Then open <http://localhost:8080> in your browser. The frontend proxies
`/data/*`, `/login/*`, and `/auth/*` to the backend on port 8787.

### Pull request checklist

1. Fork the Project
2. Create your Feature Branch (`git checkout -b feature/AmazingFeature`)
3. Commit your Changes (`git commit -m 'Add some AmazingFeature'`)
4. Push to the Branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request
