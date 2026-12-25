#!/usr/bin/env node

const { runCodingAssistant, reportStartFailure } = require("../scripts/run");

runCodingAssistant().catch((error) => {
  reportStartFailure("coding-assistant", error);
  process.exit(1);
});
