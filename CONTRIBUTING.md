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
(cd crates/frontend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines)
(cd crates/backend && cargo clippy --locked --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines)
(cd crates/backend && cargo clippy --locked --target wasm32-unknown-unknown --all-targets --all-features -- -W clippy::pedantic -D warnings -A clippy::must_use_candidate -A clippy::too_many_lines)
cargo fmt --all -- --check
cargo test --locked -p backend -p shared
cargo test --locked -p frontend --lib
cargo machete
cargo deny check
```

To run the web app locally, start the backend first and then the frontend:

```bash
# Terminal 1
cd crates/backend && worker-build && npx wrangler dev

# Terminal 2
cd crates/frontend && trunk serve --port 8080
```

Then open <http://localhost:8080> in your browser. The frontend proxies
`/data/*`, `/login/*`, and `/auth/*` to the backend on port 8787. The tracked
backend configuration uses remote D1, KV, R2, and queue bindings; see
[Run Frontend Locally](GUIDE.md#run-frontend-locally) before running it against
production data.

### Pull request checklist

1. Fork the Project
2. Create your Feature Branch (`git checkout -b feature/AmazingFeature`)
3. Commit your Changes (`git commit -m 'Add some AmazingFeature'`)
4. Push to the Branch (`git push origin feature/AmazingFeature`)
5. Open a Pull Request
