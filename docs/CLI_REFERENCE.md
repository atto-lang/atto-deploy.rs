# Deploy CLI reference

`atto-deploy` changes the code of live actors and tenants in running Atto processes, through each process's control socket. The [tutorial](TUTORIAL.md) shows it with a small program. Run `atto-deploy --help` for the full text.

| Command | Effect |
|---|---|
| `build --source FILE` | Compile an `.atto` actor; print the image, its digest and the manifest of its state layout |
| `changed --source FILE` | Print [which actor types differ](#which-actors-changed) from what the processes run, or with `--from FILE` from an older source |
| `plan --from FILE --source FILE` | Print [in which order](#in-which-order) the changed types can switch |
| `release --from FILE --source FILE` | [Take these steps](#release) in the running processes |
| `inspect` | Show each cohort: epoch, traffic share, members, current and staged image |
| `inspect --summary` | Show only [which process runs which version](#which-process-runs-which-version) |
| `stage --cohort C --image FILE --sha256 HEX` | Load a new version next to the current one, without traffic |
| `stage --cohort C --source FILE` | Build the version first, then load it |
| `traffic --cohort C --percent N` | Run the new version for N percent of the cohort's actors (0 to 100, up to two decimals) |
| `compare --cohort C --samples N` | Run a staged version on copies of live messages and say how often it behaves differently |
| `canary --cohort C --steps LIST --samples N --step-timeout SECS` | Let the process raise the traffic by itself, then promote the new version or roll it back |
| `rollback --cohort C` | Same as `traffic --percent 0`; also stops a running canary |
| `rollback --cohort C --lose-changes N` | Every actor gets exactly the state that it had before the upgrade, at the cost of at most N later changes each. If one would lose more, that process changes nothing. Needs a process that runs general actors and knows the request. Ends with status 2 while a canary runs: use a plain `rollback` first |
| `promote --cohort C` | Make the new version current; needs 100 percent |
| `abort --cohort C` | Drop the new version; needs 0 percent |
| `receipt --cohort C --operation ID` | Show what an earlier operation did |
| `keygen --out FILE --name NAME` | Write a private key for signing, and print the line that a process needs to trust it |
| `sign --key FILE --cohort C --sha256 HEX` | Print the signature of an image |

All take `--socket PATH` (or `ATTO_DEPLOY_SOCKET`), or [`--service NAME`](#all-processes-of-a-service), and `--timeout SECS`. Changes also take `--epoch N`, which refuses the change if someone else has changed the routing since epoch N.

Exit status: 0 done; 1 refused by the process; 2 bad arguments or process unreachable, nothing changed; 3 no reply, so the change may have run. In case 3 use `receipt` with the operation ID printed on stderr. With several processes there is also 4: some have the change and some do not.

## From source

```sh
export ATTOLANG_LLVMC=/opt/atto/bin/oreslang-llvmc CLANG=clang-21
atto-deploy canary --cohort pricing --source pricing.atto --steps 1,10,50,100 --samples 500 --step-timeout 120
```

`build`, `stage` and `canary` take `--source`. The actor is compiled for this machine with `$ATTOLANG_LLVMC` (default `oreslang-llvmc`) and `$CLANG` (default `clang`), which must be able to read that compiler's LLVM IR. The same source and tools give the same digest.

- `--out DIR` keeps the image and its manifest. Without it, `stage` and `canary` remove them once the process has loaded its copy. Keep them if you may want to go back to this version later.
- `--upgrade-from MANIFEST` names the manifest of the version in use. The compiler then refuses a version whose state layout cannot take over from it. Without it the process makes that check when the version is staged.
- If anything fails to build, nothing is sent to a process.

### Programs with general actors

Programs compiled by `atto-llvm`, Cranelift, the direct compiler for Java or the .NET compiler have general actors: any number of actor types, each of which is a cohort with the type's name. Add `--compiler`:

```sh
export ATTO_LLVM=/opt/atto/bin/atto-llvm CLANG=clang-22
atto-deploy stage --cohort Worker --source crew.atto --compiler atto-llvm
```

- `--compiler atto-llvm` runs `$ATTO_LLVM` (default `atto-llvm`), and `--compiler atto-cranelift` runs `$ATTO_CRANELIFT` (default `attoc-cranelift`). `$CLANG` links the image in both cases.
- Either of these two will do, also for a program that the other one compiled.
- `--compiler atto-java` runs `$ATTO_JAVA` (default `atto-java`, in `scripts/` of atto-source.java). Its image has only the type named by `--cohort`, which `build` needs too, and it runs on machines of any kind.
- `--compiler atto-net` runs `$ATTO_NET` (default `oresnet`, from a normal build of atto-source.net). It needs the .NET SDK. The image runs on machines of any kind, in processes with the same version of the Atto runtime as the compiler.
- FILE is the whole program, not one actor. `stage` changes only the type named by `--cohort`.
- There is no manifest, so `--upgrade-from` is refused. The process compares the state and the messages when the version is staged.
- The process must be linked with `ATTO_ACTOR_UPGRADE=1`, which Java and .NET programs do not need, and started with `--actor-control-socket`. Without `--compiler` the image is for a contained actor, and such a process refuses it.

The digest shows that the process loaded what was built here, not who allowed it. For that, [sign the image](#signed-images).

### Which process runs which version

```console
$ atto-deploy inspect --service shop --summary
same	main	8c1f03d97ab2	3 of 3
differs	Cart	3f2a91c07be4	2 of 3	/tmp/atto-deploy-501/shop/11.sock /tmp/atto-deploy-501/shop/12.sock
differs	Cart	91aa03bd2c55	1 of 3	/tmp/atto-deploy-501/shop/13.sock
same	Stock	77ab40e1c9d3	3 of 3
candidate	Cart	91aa03bd2c55	10.00%	1 of 3	/tmp/atto-deploy-501/shop/12.sock
```

- **One line per version**, with the first 12 digits of its code's digest. The processes are listed unless all have it. `main` is the code outside the actors, and `runtime` is the runtime that the program was built with. That line is missing if no process tells it.
- **Code, not files.** A version that was built in and the same one uploaded later count as the same. If a process does not know the code, the image's digest is shown, as `image:3f2a91c07be4`.
- **`unknown`** is a built-in version of an older compiler, or a process that is being changed right now. Such processes are never called the same. `missing` means that a process does not have the type.
- **`candidate`** is a staged version, with its share of the traffic.
- It shows differences, it does not judge them: the exit status is 0, or 2 if a process did not answer. That one is not counted.

### Which actors changed

`changed` compares a source with what processes run. It changes nothing:

```sh
atto-deploy changed --service shop --source shop.atto --compiler atto-llvm
```

```text
status	OK
changed	Cart
unchanged	Stock
added	Refund
main	unchanged
```

Each `changed` type is a cohort to `stage`.

- The compiler gives the code of each type a SHA-256 and writes it into programs and images. It covers everything that the code can reach: its own functions, shared ones, constants, state and messages. So a change in a shared function names every type that uses it. Comments, unused functions and names of functions do not count.
- `main` is the code outside the actors. A running process keeps the old one, so if it changed you also need an ordinary release. `added` types need one too, if `main` is to start them.
- **When in doubt it says `changed`.** If the types stand in another order, those that start actors count as changed. More code in `main` changes only `main`.
- Use the compiler that compiled the processes, in the same version. Another one may generate other code, and then types count as changed. If all code differs, a warning says that this may be why. The reverse also exists: a change that is only in the runtime or in the C compiler is not seen, unless you ask with `--runtime`.
- **`--runtime HEX`** also compares the runtime that the processes were built with, and prints `runtime changed` or `runtime unchanged`. An image cannot bring a new runtime, so if it changed, you need an ordinary release. A process whose runtime is too old to tell counts as changed, with a warning. This prints the digest of the runtime that a new build gets:

  | Compiler | Command | Covers |
  | --- | --- | --- |
  | LLVM, Cranelift | `scripts/runtime-code.sh cli`, or `http` for an HTTP server, in a checkout of atto-source.llvm | the runtime's sources, the C compilers and the build flags, not the linker |
  | .NET | `oresnet print-runtime-code-v1` | the runtime's assemblies, not .NET itself |
  | Java | `atto-java print-runtime-code-v1` | the runtime's class files, not the JVM |

- With several processes, what differs in one of them is `changed`. Only the version in use counts, not a candidate.
- A process that was built by an older compiler does not tell what code it runs. Its types all count as `changed`, and a warning says so. Compare two sources then: `--from` takes the one that was released.

  ```sh
  git worktree add ../running 3e0b7a1     # the commit that the processes run
  atto-deploy changed --from ../running/shop.atto --source shop.atto
  ```

- It works for programs of the LLVM, Cranelift, Java and .NET compilers with general actors. Compare two versions with the same compiler: each has digests of its own.
- `plan` says in which order to deploy types that send each other new messages.

### In which order

A type that sends a new message must not switch before the type that receives it. `plan` works the order out from both versions of the source, and talks to no process:

```sh
atto-deploy plan --from ../running/shop.atto --source shop.atto --compiler atto-cranelift
```

```text
status	OK
step	Payment
step	Cart
because	Payment before Cart: the old Payment cannot read PaymentRequest.Refund, which the new Cart sends
```

All four compilers say who sends what. For LLVM this needs a compiler from 2 January 2027 or later. The Java compiler counts a send for every type that takes such a message, so its order can be stricter than needed.

[`release`](#release) takes these steps. If you take them yourself, go on only when the type is promoted and `inspect` shows `draining 0` for it. To go back, take the steps in reverse.

- **`step A,B`:** these types send each other changed messages in both directions, so they can only switch together. `atto-deploy` cannot do that yet. Split the change into two releases: first let all of them receive the new messages, then send them.
- **`no_canary`:** belongs to the step above it. While some actors of that step run the old version and some the new one, they could send each other messages that one of them cannot read. Use `traffic --percent 100` rather than a canary, and expect refused messages until the old actors are gone.
- **`NO_ORDER` (exit status 1):** no order is safe, and `reason` says why. Usually the code outside the actors, which a running process keeps, still sends a message that the new version does not take.
- `added` types arrive with the type that starts them. `removed` types keep running until their actors stop.
- It looks at every send that the code of a type can reach, whether or not it ever runs. So an order can be stricter than needed.
- It does not cover saved (`durable`) actors. It sees neither the messages that a host program sends them, nor what they send with `self.send`, nor what is still stored. For those, keep receiving the old messages until none is left.
- The rules are in the specification, chapter 27 section 3.5.

### Release

`release` brings a new version of a whole program to running processes, one step of its [plan](#in-which-order) after the other:

```sh
atto-deploy release --service shop --from ../running/shop.atto --source shop.atto --compiler atto-cranelift
```

For each type it stages the version, gives it all actors, waits until none of them finishes old work, and then promotes it. With several processes, all of them end a step before the next one begins.

- **It checks first.** Every process must run the code of `--from`, outside the actors too. Use the compiler that built the processes, in the same version. If anything does not fit, nothing changes (exit status 2).
- **A step that does not end is taken back.** After `--step-timeout` seconds (120 if you do not say), the actors of that type return to the old version. Earlier steps stay. All messages can be read in that state.
- **It prints little.** Each step has its name and the numbers of its operations, for `receipt`. Only a process where a step failed is described in full; `inspect` describes the others.
- **To go on, run the same command again.** It looks at what each process runs and continues there, also after the command was killed.
- **To go back, swap `--from` and `--source`.**
- **Without `--steps`, all actors of a type get the version at once.** With it, each type starts with a canary, see below.
- `--drain-policy` and `--sign-with` mean the same as for `stage`. With `cancel`, `inspect` shows `messages_lost`.
- It refuses types that can only switch together, and processes that do not tell what code they run.
- A promoted version survives a restart only if the process has a store. Otherwise a warning says so.

With a canary for each type:

```sh
atto-deploy release --service shop --from ../running/shop.atto --source shop.atto --compiler atto-cranelift \
  --steps 1,10,50,100 --samples 500 --step-timeout 120
```

- `--steps` and `--samples` mean the same as for [`canary`](#automatic-canary), for one process too. `--step-timeout` is then the time for each percentage.
- **One failure ends the release.** The type gets its old version back in all processes. There is no `--failures`: an actor that could not change counts as a failure too, and the next type may send it messages that it cannot read.
- **The last percentage also waits for old work.** The version is promoted only when every actor has changed, in all processes.
- **A type that gets too few messages does not pass.** Its step runs out of time. Choose `--samples` for the quietest type that changes, or release without `--steps`. If no actor of the type is chosen in a step, that step passes at once.
- **Some types cannot have a canary.** `plan` marks them with `no_canary`: old and new actors of the type must not run side by side for long. They change at once, with a warning.
- **The state must be able to go back.** If the new version of a type cannot hand its state to the old one, the process refuses the canary and the release stops there. Go on without `--steps`.
- If the command is killed, every process takes back the version that its canary was trying, when the step runs out of time. Then run the command again.

| Exit status | Meaning |
|---|---|
| 0 | Every process has the new version |
| 1 | No safe order, or the first step was taken back: the old version runs everywhere |
| 2 | Nothing was changed |
| 3 | A process does not say how its canary ended. Look with `inspect`, then run the command again |
| 4 | Stopped after some steps. The output says which |

### Tenants

A process that runs tenants in VMs (`libtenantvm`) can offer the program that they run as a cohort. `inspect` then says `member_kind tenant`.

- `--percent` and `--steps` count tenants. A tenant switches as a whole and keeps its state.
- Use `--image` with a library from `atto-lower-guest`. `--source`, `--key-argument` and `--drain-policy` are not for tenants.
- A tenant that is in the middle of a turn switches when that ends. `on_candidate` counts those that have. Until all have, `promote` is refused.

What has to fit, and how a host offers a program: atto-source.llvm `docs/ATTO_DEPLOY_CONTROL_V1.md`, "Tenants".

## All actors of a customer together

```sh
atto-deploy stage   --cohort Cart --image v2.image --sha256 "$DIGEST" --key-argument customer
atto-deploy canary  --cohort Cart --steps 1,10,50,100 --samples 500 --step-timeout 120
```

Normally each actor is chosen by itself. `--key-argument customer` chooses by the constructor argument of that name. If `Cart` is created with `init(String customer, int number)`, this gives all carts of a customer the same version, and a percentage means customers.

- It belongs to `stage`, and to `canary` with `--source`. It holds until the version is promoted or dropped; `inspect` shows it as `key`.
- `inspect` lists what each constructor takes, such as `arguments customer:String,number:int`. The names are those of the current version. If a process does not know the name, or has the argument at another position than the others, nothing is changed in any of them.
- The position works too: `--key-argument 1` is the first argument. Use it if `inspect` shows no `arguments`, because the program comes from an older compiler.
- The argument must be an `int` or a `String`.
- Every process chooses the same customers. With several `--socket` options, all processes must have the version staged with the same key.
- It works for programs with general actors. The process needs a runtime that knows it (`rollout_key` in `inspect`); an older one is refused before anything changes.

## Actors that are still busy

```sh
atto-deploy stage --cohort Cart --image fix.image --sha256 "$DIGEST" --drain-policy cancel
```

An actor changes after its old work has ended: the receives that have begun, with their tasks, and old messages that the new version cannot read. New messages wait meanwhile. A process waits `--actor-drain-ms` for that (30 seconds by default). `--drain-policy` says what happens then:

- **`roll-back`**: the actor keeps its old code and all of its work. It counts as unhealthy. An actor that always has an open receive, for example one that waits for the next event in a loop, never changes this way.
- **`cancel`**: its receives are cancelled, with their cleanup, and the old messages are lost, although their senders were told that they had arrived. Then it changes. `inspect` counts both, see below.

Without the option, the process does what it was started with (`--actor-drain-policy`, with `=` before the value in Java, or `SourceActorDeploy.DrainPolicy` in .NET, and `roll-back` without that).

A program that was built with an older runtime, from before atto-source.llvm #2894 (2027-01-01), waits for receives only if the state fields differ.

`inspect` shows how it goes:

| Line | Meaning |
|---|---|
| `draining` | Actors that still finish old work. The numbers below are final once this is 0. |
| `receives_cancelled` | Receives that late actors gave up since the last `stage`. |
| `messages_lost` | Messages that were accepted and then dropped, since the last `stage`. |

A runtime that does not count them leaves the lines out. Each loss is also written to the standard error of the process.

- It belongs to `stage`, and to `canary` with `--source`. It holds for every move of this version, also back, until the version is promoted or dropped. `inspect` shows it as `drain`.
- With several processes, all must have the version staged with the same policy.
- It works for programs with general actors. The process needs a runtime that knows it (`drain_policy` in `inspect`); an older one is refused before anything changes.

## Signed images

A process can be given a file of trusted keys. It then takes only images that are signed with one of them.

```sh
atto-deploy keygen --out deploy.pem --name release-2027     # prints: trusted  p256 04d706... release-2027
atto-deploy stage --cohort Cart --image v2.image --sha256 "$DIGEST" --sign-with deploy.pem
```

- **The trusted line** goes into the file that the process reads at its start. It is public. `deploy.pem` is the private key: it has no password, so keep it out of repositories and readable only for you. The command refuses a key file that others can read.
- `--sign-with` belongs to `stage`, and to `canary` with `--source`. To sign on another machine, use `sign` there and `stage --signature HEX` here.
- **One signature, one cohort.** It covers the digest and the name of the cohort. An image with several actor types needs one signature for each that you deploy.
- **Processes without trusted keys** do not check signatures. The command then leaves the signature out and prints a warning. `inspect` shows `trusted_keys` for each cohort that checks them.
- A key from OpenSSL works too: `openssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:P-256 -pkeyopt ec_param_enc:named_curve`.

How a process takes the file:

| Program | Trusted keys |
| --- | --- |
| General actors, from the LLVM or the Cranelift compiler | `--actor-control-trust FILE` |
| Java, compiled program | `--actor-control-trust=FILE` |
| Java, host program | `endpoint.trust(file)` |
| .NET | `TrustedKeys` of `SourceActorDeploy` |

The options go next to `--actor-control-socket` or `--actor-control-service`. Only the owner of the file may be able to write it, or the process does not start. The format, and which attacks it stops, are in atto-common-source `contracts/v1/hot-deploy/README.md`.

## Compare before any actor changes

```sh
atto-deploy compare --cohort Payment --source shop-v2.atto --compiler atto-cranelift --samples 1000 --every 10
```

`compare` runs the new version on real messages while every actor stays on the current one. When an actor has handled a message, a hidden copy of it gets the state from before that message and the same message, and runs the new version. What the two did is compared and counted, and the copy is thrown away. Its messages are not sent and its output is not printed. With `--image`, run `stage` first and then `compare` without `--source`.

| Line | How many of the compared messages |
|---|---|
| `same` | ended with the same state and the same messages, or failed in both versions |
| `state` | ended with another state. `field` names the field that differed first |
| `messages` | sent other messages, or to other actors |
| `failed` | failed in the new version only |
| `repaired` | failed in the current version only |
| `left_out` | were chosen but could not be compared, such as one that waited |

- **Exit status:** 0 if all were the same. 1 if one was not (`DIFFERENT`), or if there were too few messages within `--wait` seconds, 120 by default (`TOO_FEW`). A difference can be what you want; you decide.
- **The version stays staged.** Go on with `canary` or `traffic`, or drop it with `abort`. The comparison ends as soon as actors move to the new version.
- **State in another form** is compared after the `upgrade` block of the new version. A difference is not carried over: the next message starts from the state of the real actor again.
- **What is refused.** A `receive` that does more than change the state of its actor, send and print would do that twice. The compiler says so, and the `reason` line names the first such thing. State with arrays is not compared yet.
- **What is not noticed.** Printed lines are not compared, and neither are `init`, `on_start` and `tear_down`.
- **Cost.** A compared message takes the time of both versions, and the actor handles nothing else meanwhile. `--every 10` takes one message in ten. An actor whose mailbox is more than half full is left alone. A new version that never ends a message would stop its actor, as it would after the deploy.
- **In several processes** each one compares `--samples` messages, and the last block adds them up.
- **Which programs.** Those with general actors whose version was built by atto-source.cranelift, or by atto-source.llvm from 2 January 2027 on. `inspect` shows `compare 1` for a process that can do it.

## Automatic canary

`atto-deploy canary --cohort C --steps 1,10,50,100 --samples 500 --step-timeout 120` starts a canary for a staged version. In each step the new version must handle `--samples` good messages before `--step-timeout` runs out. More than `--failures` failures (default 0) or a timeout rolls it back and drops it.

The command shows progress on stderr and waits for the result: 0 promoted, 1 not promoted, 3 lost sight of it. The canary runs in the process and goes on without the command; `--wait SECS` stops waiting earlier and `--wait 0` does not wait.

Repeat `--socket` to decide once for several processes, on one machine or several:

- **Steps.** All processes run the same step. It ends when each of them has handled `--samples` good messages, and the next one then starts everywhere.
- **Failures.** One process that rolls back takes the version back from all. So do more than `--failures` failures in all processes together, and a process that stops answering.
- **The command must keep running.** If it dies or loses its connections, every process rolls back by itself when its step runs out of time. So `--wait` is refused.
- **Exit status.** 0 promoted in all; 1 in none; 4 in some, because a process failed while the last step was being promoted; 3 if a process does not say how it ended. Each process is listed with its outcome.

The processes need a runtime that knows such canaries (`held_canary` in `inspect`). Older ones are refused before anything changes.

## Several processes

Repeat `--socket` to change several processes, on one machine or several:

- **Check first.** Nothing changes unless every process answers and they agree on the current and the new version.
- **One at a time.** The change stops at the first failure. Each process is listed as `done`, `already`, `refused`, `unknown`, `not changed` or `not tried`.
- **Run it again to finish.** Processes that already have the change are skipped.
- **`rollback` does not wait.** It goes to all processes at once, needs no agreement, and one that hangs or is gone does not hold up the others.

`--epoch` and `receipt` take one process.

## All processes of a service

```sh
pricing --actor-control-service pricing --          # how each process is started

atto-deploy canary --service pricing --host web1 --host web2 --expect 6 \
  --cohort Cart --source cart.atto --compiler atto-llvm --steps 1,10,50,100 --samples 500 --step-timeout 120
```

`--service NAME` finds the processes that were started under that name, so you do not list their sockets. They are then changed as described above.

- **Where.** On this machine, or with `--host` on the named machines instead, through `ssh` as [below](#other-machines). Only processes of the user you log in as are found.
- **Every machine must answer** and have at least one process. Otherwise nothing changes. `inspect` shows the processes it can find and ends with status 2.
- **`--expect N`** refuses the change unless exactly N processes are found. Use it if a missing process would matter: one that is not running cannot be noticed otherwise.
- **Processes that start meanwhile** are looked for when the change is done. The exit status is then 4; run the same command again.
- **`rollback`** goes to all processes that can be found. If a machine does not answer, or the number differs from `--expect`, it says so and ends with status 4.
- **After a crash** the process's socket stays until another process of the service starts, and changes are refused until then. If none will start, delete the file that the message names.
- **Output.** `inspect` prints a `process` line before each process, also if there is only one.
- **Directory.** `$ATTO_DEPLOY_DIR`, or `/tmp/atto-deploy-UID`. If you set the variable here, it is used on the other machines too. A service that systemd gives its own `/tmp` needs it.

It works for programs with general actors. A host of contained actors calls `atto_deploy_control_open_service_v1`.

## Other machines

```sh
atto-deploy stage --cohort pricing --image pricing.so --sha256 "$HEX" \
  --socket web1:/run/pricing/deploy.sock --socket web2:/run/pricing/deploy.sock
```

`--socket HOST:/PATH` goes through `ssh`. The path must be absolute. Nothing is installed on the other machine, and nothing new listens on its network.

- **Login.** HOST is anything your `ssh` accepts; put users, ports and keys in `~/.ssh/config`. Log in as the user that runs the process, because the process refuses anyone else. `ssh` may not ask for a password, so use a key. `ATTO_DEPLOY_SSH` names another program to run instead of `ssh`.
- **Server.** It needs a POSIX shell with `head` and `mktemp`, and an `sshd` that allows forwarding to Unix sockets (OpenSSH does by default).
- **Images.** `stage` copies the image to a private temporary directory there, and removes it when the command ends, even if the command is killed. The process checks the SHA-256 itself.
- **`--source`** builds for the machine you run it on. If the other one reports a different system or processor, nothing is sent; build the version there and use `--image`.
- **Lost connections.** The command logs in again and sends the same request under the same ID, so the change still runs at most once.
- **`rollback`** does not wait for a machine that is gone before it changes the others.

## Programs of other compilers

Java and .NET programs have the same control socket, and the commands above work for them, with these differences:

| | .NET | Java |
|---|---|---|
| Ordinary actors | Yes | Yes, in programs compiled with `ActorProgramAotCli`, and groups that a host program in Java creates |
| HTTP actors | Yes | Yes |
| Saved actors | Yes, also in NativeAOT programs | Yes |
| `--source` | Yes, for ordinary and HTTP actors, with `--compiler atto-net` | Yes, for ordinary actors, with `--compiler atto-java` |
| `changed`, `plan`, `release` | Yes, for programs with ordinary or HTTP actors | Yes, for programs with ordinary actors |
| `--key-argument` | Yes, for ordinary actors | Yes, for ordinary actors of compiled programs |
| `--drain-policy` | Yes, for ordinary actors | Yes, for ordinary actors of compiled programs |

Except for saved actors, .NET images need the JIT. How a program opens the socket: atto-source.net `docs/GENERAL_ACTOR_UPGRADE_V1.md` and `docs/DURABLE_KEYED_ACTORS_V1.md`, and atto-source.java `docs/SOURCE_ACTOR_HOT_UPGRADE_V1.md`.

Limits: you list the machines yourself, and Unix only. A promoted version survives a restart only if the process has a store; `inspect` shows `after_restart`, and `promote` prints a warning on stderr (exit status still 0) when a restart would run something else. The endpoint and its wire format are documented in atto-source.llvm `docs/ATTO_DEPLOY_CONTROL_V1.md`. The command parses its own arguments; it does not use flags-2-env yet.

Current [launcher](https://github.com/atto-lang/atto-cli) route: `atto deploy plan INPUT.json` or `atto deploy plan --live INPUT.json`. The former delegates advisory planning to the topology extension; the latter reads an exact target/candidate descriptor and requests current inventory via the read-only planning API. ATTO_TOPOLOGY_CLI selects the extension; live mode uses ATTO_CONTROL_URL and ATTO_CONTROL_TOKEN. Neither is an apply operation. See [topology planner #38](https://github.com/atto-lang/atto-deploy-stack.rs/pull/38).

Historical candidates: `atto workspace-plan --base-graph BASE.json --head-graph HEAD.json --changed-paths CHANGES.json` ([launcher #51](https://github.com/atto-lang/atto-cli/pull/51)); staged rollout planning, canary, stale-promotion refusal, abort/restart, rollback, recovery, queued-message accounting; dependency-aware rebuild/redeploy using actual deployed artifact inventory versus desired Git tree. No exact CLI spelling for the latter actions is ratified here. Zed-first candidate [#61](https://github.com/atto-lang/atto-cli/pull/61) and link profiles [#62](https://github.com/atto-lang/atto-cli/pull/62) require separate review. Explicit plan versus execution boundary; never implicitly apply.

Central recovery: [atto-cli-spec.md #6](https://github.com/atto-lang/atto-cli-spec.md/pull/6). Source inspection only; binaries and CI not executed in this pass. Do not infer release qualification or backend parity.
