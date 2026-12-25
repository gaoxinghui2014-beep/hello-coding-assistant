#!/usr/bin/env node

const { run, reportStartFailure } = require("../scripts/run");

run("ca").catch((error) => {
  reportStartFailure("ca", error);
  process.exit(1);
});
