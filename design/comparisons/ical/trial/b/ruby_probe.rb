# usage: ruby ruby_probe.rb lib file.ics start end   (GEM_HOME set to the scratch gem dir)
ENV['TZ']='UTC'; require 'time'; require 'date'
lib,file,s,e=ARGV; f=->(t){ t.to_time.getutc.strftime('%Y%m%dT%H%M%SZ') }
s=Time.parse(s); e=Time.parse(e); txt=File.binread(file).force_encoding('UTF-8')
def show(l); r=begin; yield; rescue SystemStackError,StandardError=>x; "THROW #{x.class}: #{x.message[0,140].tr("\n",' ')}"; end; puts "#{l} #{r}"; end
case lib
when 'ice_cube'
  require 'active_support'; require 'active_support/time'; require 'ice_cube'
  show('sched:'){ body=txt[/BEGIN:VEVENT.*?(END:VEVENT|\z)/m].lines.map(&:chomp).grep(/\A(DTSTART|DTEND|RRULE|RDATE|EXDATE)/).join("\n"); sch=IceCube::Schedule.from_ical(body)
    sch.duration=ENV['DUR'].to_i if ENV['DUR']
    r=sch.occurrences_between(s,e-1,spans:true); r.first(12).map{|o| f.(o.start_time)+'/'+f.(o.end_time)}.join(' ')+" (#{r.size})" }
when 'icalendar'
  require 'icalendar'
  show('parsed:'){ c=Icalendar::Calendar.parse(txt); evs=c.flat_map(&:events); evs.map{|v| "#{f.(v.dtstart)}/#{v.dtend ? f.(v.dtend) : 'nil'} dur=#{v.duration.inspect[0,60]} rid=#{v.recurrence_id&.value_ical} rrule=#{v.rrule.map(&:value_ical)} [#{v.summary}]"}.join(' | ')+" (#{evs.size} events, parse only)" }
end
