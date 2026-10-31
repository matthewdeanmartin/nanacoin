import { Component, ElementRef, effect, inject, input, viewChild } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { House } from './state';
import { Listing } from '../frozen/api/models';

@Component({selector:'nc-bar',imports:[FormsModule],template:`
 <div class="demo-bar"><a class="brand" href="../">◈ <span>NanaCoin</span></a><span class="demo-label">{{label()}} / demo</span><label class="persona">Explore as <select aria-label="Explore as" [ngModel]="s.username()" (ngModelChange)="s.switchUser($event)">@for(p of s.people();track p.id){<option [value]="p.username">{{p.display_name}}</option>}</select></label></div>`})
export class DemoBar { s=inject(House); label=input(''); }

@Component({selector:'nc-activity',template:`<div class="activity">@for(t of s.history().slice(0,limit());track t.id){<button class="activity-row" (click)="expanded=expanded===t.id?'':t.id" [attr.aria-expanded]="expanded===t.id"><span class="transaction-icon">{{s.delta(t)>=0?'↙':'↗'}}</span><span class="transaction-copy"><strong>{{t.description || t.kind}}</strong><small>{{s.date(t.created_at)}} · {{t.kind.toLowerCase()}}</small>@if(expanded===t.id){<small class="receipt">{{t.id}}@for(p of t.current_postings ?? t.postings;track p.account){<br>{{p.name}}: {{s.money(p.amount)}} NC}</small>}</span><b [class.positive]="s.delta(t)>0">{{s.delta(t)>0?'+':''}}{{s.money(s.delta(t))}} <small>NC</small></b></button>}@empty{<p class="empty">No activity yet. Send someone their first coins.</p>}</div>`})
export class Activity {s=inject(House);limit=input(6);expanded='';}

@Component({selector:'nc-card',template:`<button class="listing-card" (click)="s.inspect(item())"><span class="listing-meta">{{item().side==='BUY'?'WANTED':'AVAILABLE'}} · {{item().seller_name}}</span><span class="listing-title">{{item().title}}</span><span class="listing-description">{{item().description}}</span><span class="listing-bottom"><b>{{s.money(item().price)}} <small>NC</small></b><span>{{item().side==='BUY'?'Offer help':'Take a look'}} ↗</span></span></button>`})
export class Card { s=inject(House);item=input.required<Listing>(); }

@Component({selector:'nc-actions',imports:[FormsModule,Activity],template:`
 @if(s.notice()){<div class="toast" role="status">✓ {{s.notice()}}<button aria-label="Dismiss notification" (click)="s.notice.set('')">×</button></div>}
 <dialog #dialog (cancel)="s.close()" (click)="backdrop($event)"><div class="dialog-head"><span class="eyebrow">NanaCoin · {{s.actor().display_name}}</span><button class="icon-button" aria-label="Close dialog" (click)="s.close()">×</button></div>
 @switch(s.panel()){
 @case('send'){<h2>A little goes a long way.</h2><p>Available: {{s.money(s.balance())}} NC</p><form (ngSubmit)="review ? submit() : prepare()"><label>To<select name="to" [(ngModel)]="to" required [disabled]="review"><option value="">Choose someone</option>@for(p of s.people();track p.id){@if(p.id!==s.actor().id){<option [value]="p.account">{{p.display_name}}</option>}}</select></label><label>Amount in NC<input name="amount" inputmode="decimal" [(ngModel)]="amount" required [readOnly]="review" placeholder="0.00"></label><label>A note<input name="memo" [(ngModel)]="memo" maxlength="96" [readOnly]="review" placeholder="Thanks for walking the dog"></label>@if(review){<p class="review-note">Ready to send {{amount}} NC? Check the recipient and amount above.</p><button type="button" class="secondary" (click)="review=false">Edit</button>}<button class="primary" type="submit">{{review?'Confirm & send':'Review payment'}} →</button></form>}
 @case('listing'){@if(s.selected();as l){<span class="eyebrow">{{l.side==='BUY'?'Household request':'From the household'}} · {{l.seller_name}}</span><h2>{{l.title}}</h2><p>{{l.description || 'A little exchange that makes the house work.'}}</p><div class="price">{{s.money(l.price)}} <small>NC</small></div>@if(l.seller===s.actor().account){<p>You posted this listing. Switch to another person to respond.</p>}@else if(l.side==='BUY' || l.kind==='good_deed'){<p>Send an offer at this price. Coins move only when {{l.seller_name}} accepts.</p><button class="primary" (click)="s.offer()">Offer to help →</button>}@else{<p>Pay {{l.seller_name}} from your {{s.money(s.balance())}} NC balance.</p><button class="primary" (click)="s.purchase()">Confirm purchase · {{s.money(l.price)}} NC</button>}}}
 @case('create'){<h2>Put it out there.</h2><p>A skill, a treat, or something you need a hand with.</p><form (ngSubmit)="s.publish(title,description,price,side)"><label>I want to<select name="side" [(ngModel)]="side"><option value="SELL">Sell something</option><option value="BUY">Ask for something</option></select></label><label>Title<input name="title" [(ngModel)]="title" maxlength="80" required placeholder="A batch of homemade cookies"></label><label>Details<textarea name="description" [(ngModel)]="description" maxlength="240" rows="3"></textarea></label><label>Price in NC<input name="price" [(ngModel)]="price" inputmode="decimal" required></label><button class="primary">Publish listing →</button></form>}
 @case('offers'){<h2>Let's make a deal.</h2><p>Offers involving {{s.actor().display_name}}. Switch people to try both sides.</p>@for(o of s.offers();track o.id){<article class="offer"><span class="eyebrow">{{o.status}}</span><h3>{{s.title(o.listing)}}</h3><p>{{o.offerer_name}} · {{s.money(o.amount)}} NC</p>@if(o.status==='OPEN' && s.ledger.listingById(o.listing).seller===s.actor().account){<button class="primary" (click)="s.accept(o.id)">Accept & settle</button>}</article>}@empty{<p class="empty">No offers yet. Open a household request to offer your help.</p>}}
 @case('history'){<h2>Your money, in motion.</h2><p>Latest 100 entries. Select an entry to inspect its receipt.</p><nc-activity [limit]="100"/>}
 @case('reset'){<h2>A fresh start?</h2><p>This resets only this theme's in-memory demo. Reloading also starts fresh.</p><button class="primary" (click)="s.reset()">Reset this demo</button>}
 }
 @if(s.error()){<p class="error" role="alert">{{s.error()}}</p>}
 </dialog>`})
export class Actions {
 s=inject(House); dialog=viewChild<ElementRef<HTMLDialogElement>>('dialog');
 to='';amount='';memo='';title='';description='';price='';side:'BUY'|'SELL'='SELL';review=false;
 constructor(){effect(()=>{const mode=this.s.panel(),d=this.dialog()?.nativeElement;if(!d)return;if(mode){if(!d.open){this.to=this.s.recipient();this.amount='';this.memo='';this.review=false;this.title='';this.description='';this.price='';d.showModal();}}else d.close();});}
 prepare(){if(!this.to || !this.amount)return;this.review=true;}
 submit(){this.s.send(this.to,this.amount,this.memo);}
 backdrop(e:MouseEvent){if(e.target===this.dialog()?.nativeElement){const r=this.dialog()!.nativeElement.getBoundingClientRect();if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)this.s.close();}}
}
