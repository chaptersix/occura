require 'jscalendar'; require 'time'; f=->(t){t.getutc.strftime('%Y%m%dT%H%M%SZ')}
base={"@type"=>"Event","uid"=>"u1","updated"=>"2024-01-01T00:00:00Z","title"=>"master","timeZone"=>"America/New_York"}
R=->(h){[{"@type"=>"RecurrenceRule"}.merge(h)]}
C={ 'p1d_spring'=>base.merge("start"=>"2024-03-08T12:00:00","duration"=>"P1D","recurrenceRules"=>R.("frequency"=>"daily","count"=>3)),
'gap'=>base.merge("start"=>"2024-03-10T02:30:00","duration"=>"PT1H","recurrenceRules"=>R.("frequency"=>"daily","count"=>2)),
'overlap'=>base.merge("start"=>"2024-11-03T01:30:00","duration"=>"PT1H","recurrenceRules"=>R.("frequency"=>"daily","count"=>2)),
'override_moved'=>base.merge("start"=>"2024-05-06T12:00:00","duration"=>"PT1H","recurrenceRules"=>R.("frequency"=>"daily","count"=>5),"recurrenceOverrides"=>{"2024-05-08T12:00:00"=>{"start"=>"2024-05-08T18:00:00","title"=>"override"},"2024-05-09T12:00:00"=>{"excluded"=>true},"2024-06-01T12:00:00"=>{}}),
'override_cancelled'=>base.merge("start"=>"2024-05-06T12:00:00","duration"=>"PT1H","recurrenceRules"=>R.("frequency"=>"daily","count"=>3),"recurrenceOverrides"=>{"2024-05-07T12:00:00"=>{"status"=>"cancelled"}}),
'nomatch'=>base.merge("start"=>"2024-05-07T09:00:00","recurrenceRules"=>R.("frequency"=>"weekly","count"=>3,"byDay"=>[{"@type"=>"NDay","day"=>"mo"}])),
'weekno'=>base.merge("start"=>"2024-05-13T09:00:00","recurrenceRules"=>R.("frequency"=>"yearly","count"=>3,"byWeekNo"=>[20])),
'skip_forward'=>base.merge("start"=>"2024-01-31T09:00:00","recurrenceRules"=>R.("frequency"=>"monthly","count"=>4,"rscale"=>"gregorian","skip"=>"forward")),
'secondly_far'=>base.merge("start"=>"2000-01-01T00:00:00","recurrenceRules"=>R.("frequency"=>"secondly","count"=>1000000000)) }
C.each{|n,h| r=begin; e=Jscalendar::Event.new(h); a,b= n=='secondly_far' ? [Time.utc(2030),Time.utc(2030)+3] : [Time.utc(2024),Time.utc(2030)]; o=Jscalendar::Occurrences.new(e,from:a,to:b,limit:12,time_zone:nil,timeout:10); o.map{|x| f.(x.start_time)+"[#{x.event.to_h['title']},dur=#{x.event.to_h['duration']},#{x.event.to_h['status']}]"}.join(' '); rescue StandardError=>x; "THROW #{x.class}: #{x.message[0,120]}"; end; puts "#{n}: #{r}"}
