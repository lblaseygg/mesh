# ADR 0005: Docker for builds and for target-repo services

- Status: Accepted
- Date: 2026-11-28

## Context

Mesh is a local-first macOS application (ADR 0001). Contributors and CI still need a Linux place to compile the workspace. GPUI's Linux target links Wayland and X11, and `mesh-store` is a SQLite file. Neither of those is a reason to run the desktop window on Linux.

Separately, a target repository often starts its own dependencies with Docker Compose: a database, a queue, the service under test. An agent task checked out in its own git worktree (`mesh/<task-id>`, owned by `mesh-workspace`) needs those processes for that checkout only. Two tasks on the same repo must not share a Compose project or a host port.

Compose runs whatever images the file names. That is an approval decision for `mesh-policy`, not a sandbox. This record decides the dev container, the CI job, and the shape of a `ServiceManager` that is not implemented yet.

## Decision

### Dev container

`.devcontainer/Dockerfile` is an Ubuntu 24.04 image. The build context is the repository root. The image reads `[toolchain]` from `rust-toolchain.toml` at build time (`channel`, `components`, and `targets`) and installs that toolchain with rustup. The version is not copied into the Dockerfile as a literal. cargo-nextest is installed from the upstream prebuilt binary, pinned in the Dockerfile at 0.9.152.

The image installs the compile-time packages for GPUI's `wayland` and `x11` features and for SQLite: Wayland, Xkbcommon, X11, XCB, Vulkan, fontconfig, glib, `libsqlite3-dev`, the `sqlite3` CLI, a C toolchain, clang, pkg-config, and OpenSSL headers. Those are the libraries a headless `cargo build` of the Linux GPUI features needs. They do not start a display server.

Supported commands inside the container:

```bash
cargo build --workspace --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo nextest run --workspace --locked
```

The GUI does not run here. There is no compositor. Once `mesh-desktop` links GPUI, `cargo run -p mesh-desktop` is not a supported way to open the window in this container. Today that binary only prints a version line; that still is not the product UI. Wayland and X11 in the image are link libraries.

The image is not a Docker host. It does not install a daemon, a Docker CLI, or Compose, and it does not use Docker-in-Docker. Rebuilding the image is how a new `rust-toolchain.toml` pin gets installed.

### CI

`.github/workflows/ci.yml` keeps the macOS job as the required gate. The job is still named `fmt, clippy, nextest`, still runs on `macos-latest`, and still runs `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, and `cargo nextest run --workspace --locked`. Those flags are not relaxed.

A second job, on `ubuntu-latest`, builds `.devcontainer/Dockerfile` with Buildx and a GitHub Actions layer cache (`type=gha`, `mode=max`, scoped to this image). It loads the image into the job and runs the same three commands inside it. The image is not pushed to a registry. The workflow fails if either job fails. The Linux job does not replace the macOS job.

Branch pushes were not covered: `on.push.branches` was only `main`, and a `mesh/<task-id>` name contains a slash that `*` does not match. The trigger is now `push: branches: ['**']`, plus the existing `pull_request` trigger, so a task branch gets a run before a pull request exists. That runs the macOS gate more often. It does not drop it.

### Planned ServiceManager

Not implemented in this change. No type, no engine call, no Compose invocation lands with this record. The design below is the contract for the later change in `mesh-workspace`.

`mesh-workspace` already owns the task worktree. It will own a `ServiceManager` that starts and stops the target repository's Compose services for that worktree. The engine asks it to start, asks it to stop while the task is still alive, and always calls teardown when the task ends or aborts, including when start never succeeded. Teardown is idempotent.

Compose file discovery is the worktree root, in this order: `compose.yaml`, `compose.yml`, `docker-compose.yaml`, `docker-compose.yml`. The first that exists is the file. Nested compose files are out of scope. No file means start returns an empty set, does not ask for approval, and does not call Docker.

#### Project name

Each task gets one Compose project name, derived only from the task id, so two worktrees never share containers, networks, or volumes.

The name starts with `mesh-`. The task id is written in ASCII lowercase, every character outside `[a-z0-9_-]` becomes `-`, repeated hyphens collapse, and hyphens at either end of that sanitized id are removed. The hash suffix is the first 8 hex characters of the SHA-256 of the UTF-8 task id. An empty sanitized id produces `mesh-` plus that suffix. A non-empty sanitized id that another project Mesh still tracks already uses gets `-` and that suffix. The project name is at most 53 characters so the Compose network `{project}_default` still fits in a 63-character DNS label. Truncation keeps the hash suffix.

`docker compose` is invoked with `--project-name` set to that name and `--project-directory` set to the worktree. Build contexts and relative bind mounts resolve inside the checkout the task is editing. Mesh does not `down` a project it did not create. A Compose session the user started in a terminal is left alone.

#### Port allocation

Published host ports would collide across tasks. After approval, and only then, `ServiceManager` leases one host port per published container port from the range 40000–49999. It skips ports that are already leased or already listening. Leases are recorded in Mesh's runtime state, keyed by task id, not in the git worktree and not in the event log.

The lease is applied with a second Compose file outside the worktree (a Mesh runtime path, not a file `git status` can see). That override is passed as an extra `-f`. It changes only the host side of published ports. The container ports stay as the repository wrote them. The returned mapping is what the agent uses to reach a service.

`stop` keeps the leases, so a later `start` in the same task gets the same host ports. `teardown` releases them. If `up` fails, Mesh tears the partial project down and releases the leases.

#### Start, stop, teardown

`start` brings the project up in the background (`docker compose up -d`) after the steps in "Approval". `stop` is `docker compose stop` for that project. Containers remain, and so do the port leases. `teardown` is `docker compose down --remove-orphans --volumes` for that project only, then the override file and the leases are removed.

Task end and task abort both call teardown, even if the person who could approve a start is gone. Teardown of a project Mesh started does not ask for a second approval. A missing project is a successful teardown.

#### Logs

While services are up, `ServiceManager` follows `docker compose logs -f --no-color` for that project and appends chunks to the task stream in `mesh-store` (ADR 0001). The store does not interpret the event type. The event type is `service.log`. The payload is one JSON object: project name, service, stream (`stdout` or `stderr`), and a text chunk split on newlines and capped so one event stays small.

The follower is best-effort. If an append fails, the chunk is dropped and one `service.log_capture_failed` event is written when the store is accepting writes. A dead follower does not fail the task and does not skip teardown. The follower is stopped and flushed before `down`. These events are the captured output. They are not a record of every process the container ran, and they are not an audit of host side effects.

#### Approval

`mesh-policy` gates start. Compose can pull and run arbitrary images, and a file can set `privileged: true`, `network_mode: host`, or a bind mount of the Docker socket. Those are not made safe by running under Docker. They are why start requires a person.

Order:

1. Resolve the compose file. None: return without approval and without Docker.
2. Confirm the Docker daemon responds (`docker info`). If it does not, fail. Do not ask for approval of a start that cannot run.
3. Read the file. Collect image references and any statically visible `privileged`, host network, and Docker-socket mounts. Interpolation, `extends`, and profiles can hide more. The scan is not complete. The approval is of the file, and the scan is what the prompt shows on top of the path.
4. Ask `mesh-policy` for an action named `compose-up`, carrying the project name, the worktree path, the compose file path, and the scan. There is no auto-allow and no timeout that counts as a yes. Denial means Mesh does not run `up` and does not hold port leases.
5. Allocate ports, write the override, and run `up`.

No Docker command that starts a container runs before step 5. In particular Mesh does not run `docker compose config` or `up` in order to discover images, because those commands can already pull and build.

The process environment passed to `docker compose` is an allowlist: `PATH`, `HOME`, `USER`, `LANG`, `LC_ALL`, `DOCKER_HOST`, and `COMPOSE_*`, plus `COMPOSE_PROJECT_NAME`. Provider credentials and the rest of Mesh's environment are not forwarded. A repository that needs its own settings uses the `.env` file Compose already reads from the project directory.

#### What Docker is not

Docker in this design is how a target repository's own services are started. It is not containment for the agent.

The agent process is not placed inside these containers. Container isolation is not a boundary Mesh claims. A compose file can run as root on the daemon, mount the host, use the host network, or mount the Docker socket, and from there the usual container controls do not hold. `mesh-policy`'s approval is the control. Mesh does not describe this as OS-level sandboxing, and it does not describe the dev container as a sandbox either. The dev container is a compile environment for Mesh. `ServiceManager` talks to the Docker daemon on the machine running the macOS app.

## Consequences

- Contributors can compile and test the workspace on Linux without a Mac, and they cannot open the GPUI window there.
- CI proves the Dockerfile still builds and that fmt, clippy, and nextest pass inside it, without changing the macOS gate.
- A later `ServiceManager` has a project name, a port lease, a teardown path, a log event, and an approval action to implement against. This record does not add that code.
- An approved compose file is still arbitrary code on the Docker host. Approval is the gate that was chosen. Sandbox claims are out of the design.
