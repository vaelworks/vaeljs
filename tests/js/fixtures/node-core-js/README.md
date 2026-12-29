# node-core-js fixtures

Verbatim copies of `channels.js`, `worker_threads.js`, and `test.js`
relocated from the legacy `vaeljs-node-core/src/js/` crate (removed in
V78; archived in `vaelworks/vaeljs-rust`, tag `archive/pre-blood`).

These are test fixtures only: `tests/js/fixtures/local_message_channel.js`
and `tests/js/shared/audit_batch_4c2_node_test_perf_async.test.js`
extract segments from them verbatim, so they are kept byte-identical to
the originals. They are not shipped runtime code.
