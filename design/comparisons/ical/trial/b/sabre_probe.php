<?php
// usage: php sabre_probe.php vendor/autoload.php file.ics start end
require $argv[1]; use Sabre\VObject as V; date_default_timezone_set('UTC');
$U=new DateTimeZone('UTC'); $f=fn($d)=>$d?DateTimeImmutable::createFromInterface($d)->setTimezone($U)->format('Ymd\THis\Z'):'null';
$s=new DateTimeImmutable($argv[3]); $e=new DateTimeImmutable($argv[4]);
try { $cal=V\Reader::read(file_get_contents($argv[2])); } catch (Throwable $x){ echo 'PARSE-FAIL ',get_class($x),': ',substr($x->getMessage(),0,120),"\n"; exit; }
$show=function($label,$fn){ try{ echo $label,' ',$fn(),"\n"; }catch(Throwable $x){ echo $label,' THROW ',get_class($x),': ',substr($x->getMessage(),0,140),"\n"; } };
$show('expand:',function() use($cal,$s,$e,$f,$U){ $o=[]; $x=$cal->expand($s,$e); foreach($x->VEVENT??[] as $v){ if(count($o)>11){$o[]='...';break;} $a=$v->DTSTART->getDateTime($U); $b=isset($v->DTEND)?$v->DTEND->getDateTime($U):(isset($v->DURATION)?$a->add($v->DURATION->getDateInterval()):null); $o[]=$f($a).'/'.$f($b).'['.$v->SUMMARY.(isset($v->STATUS)?','.$v->STATUS:'').']'; } return implode(' ',$o).' ('.count($o).')'; });
$show('iter:',function() use($cal,$s,$e,$f){ $o=[]; $it=new V\Recur\EventIterator($cal,'u1@example.com'); $it->fastForward($s); while($it->valid() && $it->getDtStart()<$e && count($o)<12){ $o[]=$f($it->getDtStart()).'/'.$f($it->getDtEnd()).'['.$it->getEventObject()->SUMMARY.']'; $it->next(); } return implode(' ',$o); });
$show('freebusy:',function() use($cal,$s,$e){ $g=new V\FreeBusyGenerator($s,$e,$cal); $r=$g->getResult(); $o=[]; foreach($r->VFREEBUSY->FREEBUSY??[] as $p) $o[]=(string)$p; return implode(' ',array_slice($o,0,12)); });
