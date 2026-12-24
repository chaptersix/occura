#!/bin/bash
# polite, slow retry of Maven Central source jars (429s seen on a shared IP)
cd "$1" || exit 1
for i in 1 2 3 4 5 6 7 8; do for p in org/mnode/ical4j/ical4j/4.5.2/ical4j-4.5.2 org/dmfs/lib-recur/0.17.1/lib-recur-0.17.1 net/sf/biweekly/biweekly/0.6.8/biweekly-0.6.8; do n=$(basename $p); [ -f $n/ok ] && continue; curl -sS -m 90 -f -o $n-sources.jar https://repo.maven.apache.org/maven2/$p-sources.jar && mkdir -p $n && unzip -qo $n-sources.jar -d $n && touch $n/ok; sleep 45; done; done; ls -d */ok
