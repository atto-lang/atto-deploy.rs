# Change a running program

In this tutorial you start a small shop, change three of its four actor types while it runs, and go back. The process never stops, and its actors keep their state.

You need macOS or Linux, `clang`, SQLite, the Cranelift compiler (`attoc-cranelift`), a checkout of [atto-source.llvm](https://github.com/atto-lang/atto-source.llvm), which has the runtime, and the commands `atto` and `atto-deploy`. Both programs are in [`tutorial/`](tutorial).

## 1. Start the shop

```sh
cd docs/tutorial
attoc-cranelift emit-hosted-nominal-object-v1 shop-1.atto > shop.o
ATTO_ACTOR_UPGRADE=1 ../../../atto-source.llvm/scripts/build-native-source-cli.sh shop.o out

mkdir -m 700 store
./out/native-cli --actor-control-service shop --actor-store "$PWD/store" --
```

- `ATTO_ACTOR_UPGRADE=1` builds a program that can take new actor code.
- `--actor-control-service shop` gives it a name, so that `atto deploy` finds it.
- `--actor-store` keeps the promoted versions for the next start. It does not keep the state of the actors.

The shop says `open`. Type `ann`, and Ann buys two things:

```text
visits 1
stock: 998 left
receipt: 2 of item 7
```

The actors run at the same time, so the lines can come in another order.

## 2. See what changes

Open a second terminal in the same directory. In `shop-2.atto` the receipt shows a price. For that, `Customer` sends a new message, `Priced`, and `Receipts` understands it. `Stock` prints other words.

```sh
atto deploy changed --service shop --source shop-2.atto --compiler atto-cranelift
```

```text
unchanged	Visits
changed	Receipts
changed	Stock
changed	Customer
main	unchanged
```

The order matters: an old `Receipts` cannot read `Priced`. `plan` works it out:

```sh
atto deploy plan --from shop-1.atto --source shop-2.atto --compiler atto-cranelift
```

```text
step	Receipts
step	Customer
step	Stock
because	Receipts before Customer: the old Receipts cannot read Line.Priced, which the new Customer sends
```

## 3. Release it

```sh
atto deploy release --service shop --from shop-1.atto --source shop-2.atto --compiler atto-cranelift
```

Type `ann` again in the first terminal:

```text
visits 2
stock: 996 items left
receipt: 2 of item 7 for 500 cents
```

The code is new, but the stock went on from 998, and the visits from 1. If you stop the shop with `close` and start it again, it runs the new code at once. Its counts then start from the beginning, because these actors do not save their state.

For a careful start, use this form of the command instead. Half of the actors get the new version first, and each step waits for three good messages from them, so keep typing names while it runs:

```sh
atto deploy release --service shop --from shop-1.atto --source shop-2.atto --compiler atto-cranelift \
  --steps 50,100 --samples 3 --step-timeout 60
```

## 4. Go back

Swap the two sources. The steps then come in the opposite order where it matters: `Customer` stops sending `Priced` before `Receipts` forgets it.

```sh
atto deploy release --service shop --from shop-2.atto --source shop-1.atto --compiler atto-cranelift
```

## A mistake that the plan finds

It would be shorter to add `cents` to the message `Sold` that exists. Then neither version of `Receipts` can read what the other version of `Customer` sends, and no order is safe. `release` refuses this and changes nothing:

```text
Customer, Receipts can only switch together, which this command cannot do. Make two releases: in the first they receive the new messages, in the second they send them; no action taken.
```

So add a new message, as `shop-2.atto` does, and remove the old one in a later release.

All commands and their limits are in the [command reference](CLI_REFERENCE.md).
