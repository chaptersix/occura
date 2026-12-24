<?php // iCalendar -> JSCalendar conversion by audriga/jmap-icalendar_vcard ; usage: autoload file.ics
error_reporting(E_ERROR); require $argv[1]; $d=dirname($argv[1]).'/audriga/jmap-icalendar_vcard'; 
$r=new RecursiveIteratorIterator(new RecursiveDirectoryIterator($d)); foreach($r as $f) if(preg_match('/\.php$/',$f)&&!preg_match('/test/i',$f)) $n[]=(string)$f; echo implode("\n",array_map(fn($x)=>substr($x,strlen($d)),$n)),"\n";
