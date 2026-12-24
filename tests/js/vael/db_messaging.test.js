import { test } from "vael:test";
import { strictEqual, throws } from "node:assert/strict";
import { parseDsn, redactDsn, parseMigrationFilename } from "vael:db";
import { validateNatsSubject, validateAmqpName, validateRedisToken } from "vael:messaging";

test("vael:db parses DSNs, redacts passwords with @, and validates migrations", () => {
  const pg = parseDsn("postgres://admin:p@ss:word@db.internal:5432/app");
  strictEqual(pg.dialect, "postgres");
  strictEqual(pg.redacted, "postgres://***@db.internal:5432/app");
  strictEqual(redactDsn("mysql://u:secret@host/db"), "mysql://***@host/db");

  const mig = parseMigrationFilename("0007_create_orders.sql");
  strictEqual(mig.version, 7);
  strictEqual(mig.name, "create_orders");

  throws(() => parseDsn("ftp://host/db"));
  throws(() => parseMigrationFilename("../0001_escape.sql"));
  throws(() => parseMigrationFilename("0001_bad.txt"));
});

test("vael:messaging validates NATS subjects, AMQP names, and Redis tokens against injection", () => {
  strictEqual(validateNatsSubject("orders.created", false), true);
  strictEqual(validateNatsSubject("orders.>", true), true);
  throws(() => validateNatsSubject("orders.*", false));
  throws(() => validateNatsSubject("orders.>.created", true));
  throws(() => validateNatsSubject("orders\r\nPING", false));

  strictEqual(validateAmqpName("jobs.email"), true);
  throws(() => validateAmqpName("bad\nname"));

  strictEqual(validateRedisToken("session:abc"), true);
  throws(() => validateRedisToken("key\r\nFLUSHALL"));
});
