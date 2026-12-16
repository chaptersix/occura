#!/bin/sh
set -eu
cd "$(dirname "$0")"
for model in ./*.lean; do
  echo "Checking $model"
  lean -DwarningAsError=true "$model"
done
