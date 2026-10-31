import { Injectable, computed, signal } from '@angular/core';
import { DemoLedger } from '../frozen/demo/ledger';
import { seed } from '../frozen/demo/seed';
import { parseMoney, moneyText } from '../frozen/api/money';
import { Listing, Transaction } from '../frozen/api/models';

/** Frozen, browser-only demo. Each deployed application owns its own ledger. */
@Injectable({providedIn:'root'})
export class House {
  ledger = new DemoLedger();
  revision = signal(0);
  username = signal('sam');
  panel = signal('');
  notice = signal('');
  error = signal('');
  selected = signal<Listing | null>(null);
  recipient = signal('');
  constructor() { seed(this.ledger); }
  actor = computed(() => { this.revision(); return this.ledger.userByName(this.username())!; });
  people = computed(() => { this.revision(); return this.ledger.allUsers(this.actor()).filter(p=>p.kind !== 'bot'); });
  balance = computed(() => { this.revision(); return this.ledger.balanceOf(this.actor().account); });
  listings = computed(() => { this.revision(); return this.ledger.allListings('ACTIVE'); });
  offers = computed(() => { this.revision(); return this.ledger.offersFor(this.actor()); });
  history = computed(() => { this.revision(); return this.ledger.history(this.actor().account,100).transactions; });
  supply = computed(() => { this.revision(); return this.ledger.ledger(1).circulation; });
  money = (amount:number) => moneyText(amount,this.ledger.decimals);
  date = (at:number) => new Date(at*1000).toLocaleDateString('en-US',{month:'short',day:'numeric'});
  delta(t:Transaction) { return (t.current_postings ?? t.postings).find(p=>p.account===this.actor().account)?.amount ?? 0; }
  switchUser(name:string) { this.username.set(name); this.close(); this.notice.set(''); }
  open(panel:string) { this.error.set(''); this.notice.set(''); this.panel.set(panel); }
  close() { this.panel.set(''); this.error.set(''); }
  pay(account='') { this.recipient.set(account); this.open('send'); }
  inspect(listing:Listing) { this.selected.set(listing); this.open('listing'); }
  run(action:()=>unknown,success:string) {
    this.error.set('');
    try { action(); this.revision.update(v=>v+1); this.close(); this.notice.set(success); return true; }
    catch(e) { this.error.set(e instanceof Error ? e.message : String(e)); return false; }
  }
  send(to:string,amount:string,memo:string) {
    return this.run(()=>{
      const value=parseMoney(amount,this.ledger.decimals);
      if(value<=0) throw new Error('Enter an amount greater than zero.');
      if(new TextEncoder().encode(memo).length>96) throw new Error('Keep the note within 96 bytes.');
      this.ledger.transfer(this.actor(),to,value,memo.trim() || 'A little something');
    },'Coins sent. Your balance and activity are up to date.');
  }
  purchase() { const l=this.selected()!; this.run(()=>{
    if(l.side==='BUY') throw new Error('Respond to this request with an offer.');
    this.ledger.purchase(this.actor(),l.id);
  },'Purchased! The payment is recorded in your activity.'); }
  offer() { const l=this.selected()!; this.run(()=>this.ledger.makeOffer(this.actor(),l.id,l.price,'I can help!'),'Offer sent. The listing owner can accept it from Offers.'); }
  accept(id:string) { this.run(()=>this.ledger.acceptOffer(this.actor(),id),'Offer accepted and payment recorded.'); }
  publish(title:string,description:string,price:string,side:'BUY'|'SELL') {
    this.run(()=>{
      if(title.length>80 || description.length>240) throw new Error('Use a shorter title or description.');
      this.ledger.createListing(this.actor(),{title,description,price:parseMoney(price,this.ledger.decimals),side,economic_kind:'OTHER',quantity_milli:1000,unit:'EACH'});
    },'Your listing is on the household board.');
  }
  title(id:string) { return this.ledger.listingById(id).title; }
  reset() { this.ledger=new DemoLedger(); seed(this.ledger); this.revision.update(v=>v+1); this.close(); this.notice.set('Fresh household, ready to explore.'); }
}
