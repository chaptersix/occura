#!/bin/bash
# usage: run_all.sh BASEDIR [case-glob] ; one process per case and library, 20 s timeout, 4 GB address/heap caps
B=$1; G=${2:-*}; export GEM_HOME=$B/ruby/gems GEM_PATH=$B/ruby/gems TZ=UTC; J="java -Xmx2g -cp $B/java/classes:$B/java/lib/*"; unset JAVA_TOOL_OPTIONS _JAVA_OPTIONS
mkdir -p $B/out/raw
one(){ local n=$1 c=$2 s=$3 e=$4; shift 4; local o=$B/out/raw/$c.$n; local t0=$(date +%s.%N)
 timeout 20 "$@" $s $e > $o 2>$o.err; local rc=$?; local dt=$(echo "$(date +%s.%N) - $t0"|bc); [ $rc = 124 ] && echo "TIMEOUT 20s" >> $o; [ $rc != 0 ] && [ $rc != 124 ] && echo "EXIT $rc $(head -c 200 $o.err|tr '\n' ' ')" >> $o; [ "${dt%.*}" != "" ] && [ "${dt%.*}" -ge 3 ] 2>/dev/null && echo "time ${dt}s" >> $o; rm -f $o.err; }
export -f one; export B J
while IFS=$'\t' read -r c s e; do [[ $c == $G ]] || continue; F=$B/cases/$c.ics
 one libical3 $c $s $e $B/c/probe $F &
 one libical4 $c $s $e $B/c/probe4 $F &
 one sabre $c $s $e php -d memory_limit=2G $B/scripts/sabre_probe.php $B/php/vendor/autoload.php $F &
 one icalnet $c $s $e dotnet $B/dotnet/bin/probe.dll $F &
 for l in gocal goical rrulego golangical; do one $l $c $s $e $B/go/probe $l $F & done
 wait
 for l in ice_cube icalendar; do one $l $c $s $e ruby $B/scripts/ruby_probe.rb $l $F & done
 for l in ical4j biweekly librecur google; do one $l $c $s $e $J JavaProbe $l $F & done
 wait
done < $B/cases/index.tsv
