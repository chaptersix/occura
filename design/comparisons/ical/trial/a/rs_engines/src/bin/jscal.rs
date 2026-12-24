// usage: jscal <cases.json>
use calcard_next::{common::timezone::Tz,jscalendar::JSCalendar};use serde_json::{Value,json};use jiff1::Timestamp;
fn iso(t:Timestamp)->String{t.to_string().replace(":00Z","Z")}
fn main(){let c:Value=serde_json::from_str(&std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap()).unwrap();
 for (n,k) in c.as_object().unwrap(){println!("== {n}\n   EXP {}",k["exp"].as_array().unwrap().iter().map(|x|x.as_str().unwrap()).collect::<Vec<_>>().join(" "));
  let mut o=k["obj"].clone();let r=o.as_object_mut().unwrap().remove("rule");
  let ts=|x:&str|format!("{}Z",k[x].as_str().unwrap()).parse::<Timestamp>().unwrap();
  if let Some(r)=&r{o["recurrenceRules"]=json!([r]);}
  let s=o.to_string();
  match JSCalendar::<String,String>::parse(&s){Err(e)=>println!("  calcard-next : PARSE ERROR {e:?}"),Ok(j)=>{let x=j.expand_between(Tz::UTC,ts("from"),ts("to"),100);
    println!("  calcard-next : {}{}",x.instances.iter().map(|i|format!("{}/{}",iso(i.start.timestamp()),iso(i.end.timestamp()))).collect::<Vec<_>>().join(" "),x.errors.iter().map(|e|format!(" (error {:?})",e.error)).collect::<String>());}}
  match jscalendar_kit::json::expand_recurrence_value(json!([o]),json!({"from":k["from"],"to":k["to"]}),Value::Null){Err(e)=>println!("  jscalendar-kit(rs) : ERROR {e:?}"),
    Ok(v)=>println!("  jscalendar-kit(rs) : {}",v.as_array().map(|a|a.iter().map(|d|format!("{}[{}]+{}",d["start"].as_str().unwrap_or("?"),d["timeZone"].as_str().unwrap_or("?"),d["duration"].as_str().unwrap_or("?"))).collect::<Vec<_>>().join(" ")).unwrap_or(v.to_string()))}
 }}
